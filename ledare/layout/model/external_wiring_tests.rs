// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exhaustive graph-partition parity, geometry/attachment, finishing,
//! terminal, policy, `can_leave_open`, and `no_connect()` unit tests for
//! [`crate`] (`external_wiring`).

use super::*;

use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry as CellGeometry, Library, Shape};
use circuit_rust_proto::ledare::{Connection, Instance, Netlist, Port};
use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Rule};
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    ConnectRequirement, FinishingKind, FinishingProvenance, ForwardedCopy, RequirementOrigin,
    RunContribution, SiteOrigin, TerminalPiece, WholeForwardRequirement, requirement_origin,
};

// ---------------------------------------------------------------------------
// Helpers for constructing synthetic PDKs, Trees, Modules, Interfaces, and
// DrawingBindings in unit tests.
// ---------------------------------------------------------------------------

fn rect_pb(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn reg(rects: &[(i64, i64, i64, i64)]) -> Region {
    Region::from_rects(
        rects
            .iter()
            .map(|&(x0, y0, x1, y1)| Rect::new(x0, y0, x1, y1)),
    )
    .unwrap()
}

fn load_pdk(env_var: &str) -> Pdk {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env {env_var}"));
    let path = rf.rlocation(&rel).expect("rlocation");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    build_decode::decode(&bytes).expect("decode Pdk")
}

/// Synthetic PDK with asymmetric cut enclosures (`sides = 20, ends = 50`) and
/// `min_width_nm = 200` on `m1..m4` for clean exact-coordinate geometry tests.
fn test_pdk() -> Pdk {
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

fn tree_with_shapes(shapes: Vec<Shape>) -> Tree {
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

fn mk_shape(layer: &str, net: &str, r: (i64, i64, i64, i64), relaxed_strip: bool) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
        relaxed_strip,
        ..Default::default()
    }
}

fn mk_site(
    key: &str,
    layer: &str,
    rects: &[(i64, i64, i64, i64)],
    optional_site: bool,
    origins: Vec<(&str, &str, &str)>,
) -> Site {
    Site {
        key: key.to_string(),
        layer: layer.to_string(),
        region: MessageField::some(reg(rects).to_proto()),
        optional_site,
        origins: origins
            .into_iter()
            .map(|(inst, port, sk)| SiteOrigin {
                instance: inst.to_string(),
                port: port.to_string(),
                site_key: sk.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn mk_port(name: &str, can_leave_open: bool, sites: Vec<Site>) -> InterfacePort {
    let single_unnamed_site = sites.len() == 1 && sites[0].key.is_empty();
    InterfacePort {
        name: name.to_string(),
        can_leave_open,
        single_unnamed_site,
        sites,
        ..Default::default()
    }
}

fn mk_connect(port: &str, form: ConnectForm, keys: &[&str]) -> Requirement {
    Requirement {
        port: port.to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(form),
            site_keys: keys.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mk_whole_forward(port: &str, inst: &str, child_port: &str, keys: &[&str]) -> Requirement {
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
                site_keys: keys.iter().map(|s| (*s).to_string()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn mk_iface(ports: Vec<InterfacePort>, requirements: Vec<Requirement>) -> PhysicalInterface {
    PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        ports,
        requirements,
        ..Default::default()
    }
}

fn mk_module(ports: &[&str], instances: &[(&str, &[(&str, &str)])]) -> Module {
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
struct ParentBuilder {
    shapes: Vec<Shape>,
    db: DrawingBindings,
    next_id: usize,
}

impl ParentBuilder {
    fn next_cid(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("c:{id}")
    }

    fn add_wire(&mut self, layer: &str, net: &str, r: (i64, i64, i64, i64)) -> u32 {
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

    fn add_via_cut(
        &mut self,
        via_name: &str,
        cut_layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        self.add_scoped_via_cut("", via_name, cut_layer, net, r)
    }

    fn add_scoped_via_cut(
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

    fn add_via_pad(
        &mut self,
        via_name: &str,
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        self.add_scoped_via_pad("", via_name, layer, net, r)
    }

    fn add_scoped_via_pad(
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

    fn add_terminal(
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

    fn add_forwarded_copy(&mut self, layer: &str, net: &str, r: (i64, i64, i64, i64)) -> u32 {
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

    fn add_forwarded_copy_origin(
        &mut self,
        origin: (&str, &str, &str),
        parent: (&str, &str),
        layer: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let (instance, child_port, child_site_key) = origin;
        let (parent_port, parent_site_key) = parent;
        let idx = self.add_forwarded_copy(layer, parent_port, r);
        let pin_idx = self.db.forwarded_copies.len() as u32;
        self.db.forwarded_copies.push(ForwardedCopy {
            instance: instance.to_string(),
            child_port: child_port.to_string(),
            child_site_key: child_site_key.to_string(),
            parent_port: parent_port.to_string(),
            parent_site_key: parent_site_key.to_string(),
            layer: layer.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            pin_index: pin_idx,
            region: MessageField::some(reg(&[r]).to_proto()),
            ..Default::default()
        });
        idx
    }

    fn add_finishing(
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

    fn finish(self) -> (Tree, DrawingBindings) {
        (tree_with_shapes(self.shapes), self.db)
    }
}

// ===========================================================================
// 1. Exhaustive Graph-Partition Parity Tests (877 partitions: 15,786 + 13,155
//    + 448 comparisons against brute-force subset enumeration)
// ===========================================================================

/// Generates all set partitions of `0..n` as restricted growth strings
/// (`part[i]` = component id of element `i`). For `n = 7`, produces Bell(7) = 877.
fn all_set_partitions(n: usize) -> Vec<Vec<usize>> {
    fn rec(
        n: usize,
        idx: usize,
        max_block: usize,
        cur: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        if idx == n {
            out.push(cur.clone());
            return;
        }
        for b in 0..=max_block {
            cur.push(b);
            let next_max = if b == max_block {
                max_block + 1
            } else {
                max_block
            };
            rec(n, idx + 1, next_max, cur, out);
            cur.pop();
        }
    }
    let mut out = Vec::new();
    let mut cur = Vec::with_capacity(n);
    rec(n, 0, 0, &mut cur, &mut out);
    out
}

fn to_comp_choices(partition: &[usize], raw: &[&[usize]]) -> Vec<BTreeSet<CompId>> {
    raw.iter()
        .map(|grp| grp.iter().map(|&elem| partition[elem]).collect())
        .collect()
}

/// Brute-force oracle for an exported net: every subset `S ⊆ all_exports` that
/// satisfies every public choice (`∀ P: S ∩ P ≠ ∅`) must share a component with
/// every internal choice (`∀ I: comp(S) ∩ comp(I) ≠ ∅`).
fn brute_force_exported_holds(
    partition: &[usize],
    internal_raw: &[&[usize]],
    public_raw: &[&[usize]],
    all_exports: &[usize],
) -> bool {
    let internal_comps = to_comp_choices(partition, internal_raw);
    let m = all_exports.len();
    for mask in 0u32..(1u32 << m) {
        let mut chosen_exports: BTreeSet<usize> = BTreeSet::new();
        for (bit, &ex) in all_exports.iter().enumerate() {
            if (mask & (1 << bit)) != 0 {
                chosen_exports.insert(ex);
            }
        }
        // Does `chosen_exports` satisfy every published public choice?
        let meets_public = public_raw
            .iter()
            .all(|p| p.iter().any(|ex| chosen_exports.contains(ex)));
        if !meets_public {
            continue;
        }
        let hookup_comps: BTreeSet<CompId> =
            chosen_exports.iter().map(|&ex| partition[ex]).collect();
        let reaches_all = internal_comps
            .iter()
            .all(|ic| ic.iter().any(|c| hookup_comps.contains(c)));
        if !reaches_all {
            return false;
        }
    }
    true
}

#[test]
fn exhaustive_877_partition_parity_internal_exported_optional_and_redundancy() {
    // Elements 0..4 are internal sites a, b, c, d; elements 4..7 are exports e, f, g.
    let partitions = all_set_partitions(7);
    assert_eq!(partitions.len(), 877, "Bell(7) must be exactly 877");

    let internal_families: [&[&[usize]]; 3] = [
        &[&[0], &[1], &[2], &[3]], // (a)(b)(c)(d)
        &[&[0], &[1], &[2, 3]],    // (a)(b)(cd)
        &[&[0, 1], &[2, 3]],       // (ab)(cd)
    ];

    // Part 1: 877 * 3 * 6 = 15,786 comparisons (internal net + 5 exported configs).
    let exported_families: [&[&[usize]]; 5] = [
        &[&[4]],             // (e)
        &[&[4], &[5], &[6]], // (e)(f)(g)
        &[&[4, 5, 6]],       // (efg)
        &[&[4, 5], &[6]],    // (ef)(g)
        &[&[4, 5], &[5, 6]], // (ef)(fg)
    ];
    let all_exports = [4usize, 5, 6];
    let mut main_comparisons = 0usize;

    for part in &partitions {
        for &int_fam in &internal_families {
            let int_comps = to_comp_choices(part, int_fam);

            // (a) Internal net: compare `common_component` against trying every component.
            let algo_internal = common_component(&int_comps).is_some();
            let max_c = *part.iter().max().unwrap();
            let brute_internal = (0..=max_c).any(|c| int_comps.iter().all(|ic| ic.contains(&c)));
            assert_eq!(
                algo_internal, brute_internal,
                "internal net mismatch on partition {part:?}, internal {int_fam:?}"
            );
            main_comparisons += 1;

            // (b) 5 exported configs: compare `check_exported_policy_choices` against
            //     brute-force enumeration of all permitted export subsets.
            for &pub_fam in &exported_families {
                let pub_comps = to_comp_choices(part, pub_fam);
                let algo_res = check_exported_policy_choices(&int_comps, &pub_comps);
                let brute = brute_force_exported_holds(part, int_fam, pub_fam, &all_exports);
                assert_eq!(
                    algo_res.is_ok(),
                    brute,
                    "exported parity mismatch on partition {part:?}, internal {int_fam:?}, \
                     public {pub_fam:?}"
                );
                // Whenever `check_exported_policy_choices` rejects uncovered choice `bad_i`,
                // verify picking one export outside `I` from each `P` yields a valid
                // counterexample meeting every public choice while missing `I`!
                if let Err(bad_i) = algo_res {
                    let bad_ic = &int_comps[bad_i];
                    let mut ce_exports: BTreeSet<usize> = BTreeSet::new();
                    for p in pub_fam {
                        let picked = p
                            .iter()
                            .copied()
                            .find(|&ex| !bad_ic.contains(&part[ex]))
                            .expect("uncovered public choice must have an export outside I");
                        ce_exports.insert(picked);
                    }
                    assert!(
                        pub_fam
                            .iter()
                            .all(|p| p.iter().any(|ex| ce_exports.contains(ex))),
                        "counterexample must meet every published choice"
                    );
                    assert!(
                        ce_exports.iter().all(|&ex| !bad_ic.contains(&part[ex])),
                        "counterexample must miss uncovered internal choice I"
                    );
                }
                main_comparisons += 1;
            }
        }
    }
    assert_eq!(main_comparisons, 15_786);

    // Part 2: Optional exports (877 * 3 * 5 = 13,155 comparisons). Unlisted
    // exports in {e, f, g} are optional and may still appear in parent hookups.
    let optional_public_families: [&[&[usize]]; 5] = [
        &[&[4]],             // (e)        [f, g optional]
        &[&[4], &[5]],       // (e)(f)     [g optional]
        &[&[4, 5]],          // (ef)       [g optional]
        &[&[4, 5], &[5, 6]], // (ef)(fg)
        &[&[4], &[5, 6]],    // (e)(fg)
    ];
    let mut optional_comparisons = 0usize;
    for part in &partitions {
        for &int_fam in &internal_families {
            let int_comps = to_comp_choices(part, int_fam);
            for &pub_fam in &optional_public_families {
                let pub_comps = to_comp_choices(part, pub_fam);
                let algo = check_exported_policy_choices(&int_comps, &pub_comps).is_ok();
                let brute = brute_force_exported_holds(part, int_fam, pub_fam, &all_exports);
                assert_eq!(
                    algo, brute,
                    "optional export parity mismatch on partition {part:?}, internal {int_fam:?}, \
                     public {pub_fam:?}"
                );
                optional_comparisons += 1;
            }
        }
    }
    assert_eq!(optional_comparisons, 13_155);

    // Part 3: Choice redundancy (448 comparisons across all 127 nonempty
    // families of distinct nonempty subsets of {e, f, g}).
    let nonempty_choices: Vec<BTreeSet<CompId>> = (1u8..8u8)
        .map(|mask| {
            let mut s = BTreeSet::new();
            for bit in 0..3 {
                if (mask & (1 << bit)) != 0 {
                    s.insert(bit);
                }
            }
            s
        })
        .collect();
    let allowed_subsets = |fam: &[BTreeSet<CompId>]| -> u16 {
        let mut bits = 0u16;
        // Include empty subset (mask = 0) through full subset (mask = 7).
        for sub_mask in 0u8..8u8 {
            let meets_all = fam
                .iter()
                .all(|choice| choice.iter().any(|&elem| (sub_mask & (1u8 << elem)) != 0));
            if meets_all {
                bits |= 1u16 << sub_mask;
            }
        }
        bits
    };
    let mut redundancy_comparisons = 0usize;
    for fam_mask in 1u32..(1u32 << nonempty_choices.len()) {
        let fam: Vec<BTreeSet<CompId>> = nonempty_choices
            .iter()
            .enumerate()
            .filter(|&(i, _)| (fam_mask & (1 << i)) != 0)
            .map(|(_, c)| c.clone())
            .collect();
        let full_allowed = allowed_subsets(&fam);
        for idx in 0..fam.len() {
            let without: Vec<BTreeSet<CompId>> = fam
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != idx)
                .map(|(_, c)| c.clone())
                .collect();
            let brute_redundant = allowed_subsets(&without) == full_allowed;
            let algo_redundant = is_public_choice_redundant(&fam, idx);
            assert_eq!(
                algo_redundant, brute_redundant,
                "redundancy mismatch on family {fam:?} idx {idx}"
            );
            redundancy_comparisons += 1;
        }
    }
    assert_eq!(redundancy_comparisons, 448);
}

// ===========================================================================
// 2. Real Dual-PDK Descriptor WiringRules Verification
// ===========================================================================

#[test]
fn wiring_rules_loads_gf180_and_sky130_min_widths_and_asymmetric_cut_enclosures() {
    let gf = WiringRules::from_pdk(&load_pdk("GF180MCUD"));
    assert_eq!(gf.min_width_nm("m1"), 230);
    assert_eq!(gf.min_width_nm("m2"), 280);
    assert_eq!(gf.min_width_nm("m3"), 280);
    assert!(gf.is_cut("via2"));
    assert!(gf.is_conductor("m2"));
    assert!(gf.is_conductor("diff"));
    let (gf_sides, gf_ends) = gf.cut_enclosure("m3", "via3");
    assert!(
        gf_sides >= 10 && gf_ends > gf_sides,
        "gf180 m3/via3 ({gf_sides}, {gf_ends})"
    );

    let sky = WiringRules::from_pdk(&load_pdk("SKY130A"));
    assert_eq!(sky.min_width_nm("m1"), 140);
    assert_eq!(sky.min_width_nm("m2"), 140);
    assert_eq!(sky.min_width_nm("m3"), 300);
    assert!(sky.is_cut("via2"));
    assert!(sky.is_conductor("li"));
    let (sky_sides, sky_ends) = sky.cut_enclosure("m3", "via3");
    assert!(
        sky_sides >= 60 && sky_ends > sky_sides,
        "sky130 m3/via3 ({sky_sides}, {sky_ends})"
    );
}

// ===========================================================================
// 3. Same-Layer Continuous Cross-Section & Cut-Enclosure Geometry Tests
// ===========================================================================

#[test]
fn same_layer_join_exact_cross_section_cases() {
    // Full-width vertical abutting seam (len = 200 >= 200).
    let a = reg(&[(0, 0, 100, 200)]);
    let b = reg(&[(100, 0, 200, 200)]);
    let w = same_layer_join_witness(&a, &b, 200).expect("abutting vertical seam passes");
    assert_eq!(w.length_nm, 200);
    assert_eq!((w.x0, w.x1, w.y0, w.y1), (100, 100, 0, 200));

    // Full-width horizontal abutting seam.
    let ah = reg(&[(0, 0, 200, 100)]);
    let bh = reg(&[(0, 100, 200, 200)]);
    let wh = same_layer_join_witness(&ah, &bh, 200).expect("abutting horizontal seam passes");
    assert_eq!(wh.length_nm, 200);
    assert_eq!((wh.x0, wh.x1, wh.y0, wh.y1), (0, 200, 100, 100));

    // Shallow full-width T join (10 nm overlap depth x 200 nm width).
    let t_stem = reg(&[(0, 0, 110, 200)]);
    let t_bar = reg(&[(100, -100, 300, 300)]);
    let wt = same_layer_join_witness(&t_stem, &t_bar, 200).expect("shallow full-width T passes");
    assert_eq!(wt.length_nm, 200);

    // Subdivided abutting wire (two 100 nm halves forming one 200 nm seam).
    let sub_a = reg(&[(0, 0, 100, 100), (0, 100, 100, 200)]);
    assert!(same_layer_join_witness(&sub_a, &b, 200).is_some());

    // Corner touch (len = 0) rejected.
    let c1 = reg(&[(0, 0, 100, 100)]);
    let c2 = reg(&[(100, 100, 200, 200)]);
    assert!(same_layer_join_witness(&c1, &c2, 200).is_none());
    assert!(same_layer_join_witness(&c1, &c2, 1).is_none());

    // Narrow corner clip (50 nm x 50 nm < 200 nm) rejected.
    let clip1 = reg(&[(0, 0, 150, 150)]);
    let clip2 = reg(&[(100, 100, 300, 300)]);
    assert!(same_layer_join_witness(&clip1, &clip2, 200).is_none());

    // Two disconnected spans (120 nm + 120 nm = 240 nm >= 200 nm, gap 20 nm) MUST NOT sum.
    let split = reg(&[(0, 0, 100, 120), (0, 140, 100, 260)]);
    let solid = reg(&[(100, 0, 200, 260)]);
    assert!(same_layer_join_witness(&split, &solid, 200).is_none());

    // Checkerboard corner-touching stairs must NOT sum across a 0-width point.
    let stair = reg(&[(0, 0, 100, 120), (100, 120, 200, 240)]);
    let plate = reg(&[(0, 0, 200, 240)]);
    assert!(same_layer_join_witness(&stair, &plate, 200).is_none());
}

#[test]
fn cut_enclosure_accepts_both_asymmetric_orientations_and_rejects_notch() {
    // Cut 100x100 at [100, 200]x[100, 200], sides=20, ends=50:
    // horizontal needs [50, 250]x[80, 220]; vertical needs [80, 220]x[50, 250].
    let cut = Rect::new(100, 100, 200, 200);
    assert!(rect_enclosed_in_region(
        &reg(&[(50, 80, 250, 220)]),
        &cut,
        20,
        50
    ));
    assert!(rect_enclosed_in_region(
        &reg(&[(80, 50, 220, 250)]),
        &cut,
        20,
        50
    ));
    assert!(!rect_enclosed_in_region(
        &reg(&[(80, 80, 220, 220)]),
        &cut,
        20,
        50
    ));

    // L-shaped region with a notch removing [150, 250]x[150, 250] rejects cut enclosure.
    let l_shape = reg(&[(50, 80, 250, 150), (50, 150, 150, 220)]);
    assert!(!rect_enclosed_in_region(&l_shape, &cut, 20, 50));
}

// ===========================================================================
// 4. Via Landing, Stacking, Wire vs Via-Pad, Mating Seam, and Finishing Tests
// ===========================================================================

#[test]
fn via_landing_single_site_vs_straddle_notch_m2_m3_bridge_and_missing_cut() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Single site on m2 [0, 300]x[0, 300], valid via2 landing (cut [100, 200]^2,
    //     m2 pad [50, 250]x[80, 220], m3 pad + m3 export wire).
    let child_one = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let parent_iface = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m3", &[(0, 0, 400, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["a"], &[("X1", &[("a", "a")])]);

    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 400, 300));
    pb.add_via_pad("v0", "m2", "a", (50, 80, 250, 220));
    pb.add_via_cut("v0", "via2", "a", (100, 100, 200, 200));
    pb.add_via_pad("v0", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_one,
        }],
    });
    assert!(res.passed, "valid via landing must pass: {:?}", res.entries);

    // (b) Via landing straddling TWO adjacent m2 sites (`left` [0, 200]x[0, 300],
    //     `right` [200, 400]x[0, 300]) MUST fail even though their union covers it.
    let child_two = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(200, 0, 400, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "a",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 400, 300));
    pb.add_via_pad("v_straddle", "m2", "a", (100, 80, 300, 220));
    pb.add_via_cut("v_straddle", "via2", "a", (150, 100, 250, 200));
    pb.add_via_pad("v_straddle", "m3", "a", (100, 80, 300, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_two,
        }],
    });
    assert!(!res.passed, "straddling via landing must be rejected");
    assert!(res.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.diagnostics
                .iter()
                .any(|d| d.rule == "via_landing" && d.message.contains("straddles"))
    }));

    // (c) Via landing spanning a notch of an L-shaped site (overlapping both arms)
    //     MUST fail even when another valid route feeds the site!
    let child_l = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 300, 150), (0, 150, 150, 300), (300, 0, 600, 300)],
                false,
                vec![],
            )],
        )],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 600, 300));
    // Good via on the right arm [300, 600]x[0, 300]:
    pb.add_via_pad("v_good", "m2", "a", (350, 80, 550, 220));
    pb.add_via_cut("v_good", "via2", "a", (400, 100, 500, 200));
    pb.add_via_pad("v_good", "m3", "a", (350, 80, 550, 220));
    // Bad via spanning the notch [150, 300]x[150, 300]:
    pb.add_via_pad("v_notch", "m2", "a", (80, 80, 260, 260));
    pb.add_via_cut("v_notch", "via2", "a", (120, 120, 220, 220));
    pb.add_via_pad("v_notch", "m3", "a", (80, 80, 260, 260));
    let (tree, db) = pb.finish();
    let parent_wide = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m3", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_wide,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_l,
        }],
    });
    assert!(
        !res.passed,
        "failed requested notch landing must be reported even when another route feeds the site"
    );
    assert!(res.entries.iter().any(|e| {
        e.key.contains("v_notch")
            && e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }));

    // (d) Valid m2-m3 bridge via one parent via2 connecting child's m2 site and
    //     overlying m3 site of the SAME pin (`all_of = ["low", "high"]`), exported
    //     only via `low` (or parent wire on m3)!
    let child_stacked = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![
                mk_site("low", "m2", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("high", "m3", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "a",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["low", "high"],
        )],
    );
    let parent_export_low = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 300, 300)],
                false,
                vec![("X1", "a", "low")],
            )],
        )],
        vec![],
    );
    // With actual via2 cut: PASSES (and derives can_leave_open = true!).
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_bridge", "m2", "a", (50, 80, 250, 220));
    pb.add_via_cut("v_bridge", "via2", "a", (100, 100, 200, 200));
    pb.add_via_pad("v_bridge", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_export_low,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_stacked,
        }],
    });
    assert!(
        res.passed,
        "valid m2-m3 bridge must pass: {:?}",
        res.entries
    );
    assert_eq!(res.derived_can_leave_open.get("a"), Some(&true));

    // Without via2 cut (missing cut; overlap in plan + pads only): FAILS!
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_nocut", "m2", "a", (50, 80, 250, 220));
    pb.add_via_pad("v_nocut", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_export_low,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_stacked,
        }],
    });
    assert!(!res.passed, "missing cut between m2 and m3 sites must fail");
    assert_eq!(res.derived_can_leave_open.get("a"), Some(&false));
}

#[test]
fn via_pad_is_never_retried_as_same_layer_wire_unlike_genuine_wire_at_same_rect() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();
    let child = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let parent = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m2", &[(200, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["a"], &[("X1", &[("a", "a")])]);

    // Case 1: Genuine parent wire [200, 600]x[0, 300] overlapping child site on
    // [200, 300]x[0, 300] (vertical span 300 >= 200) -> PASSES.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "a", (200, 0, 600, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(res.passed, "genuine wire must attach: {:?}", res.entries);

    // Case 2: ViaPad at the EXACT same overlap [200, 400]x[0, 300] (hanging outside
    // child site, no cut inside site) connected to parent wire [350, 600]x[0, 300]
    // -> FAILS because ViaPad is NEVER retried as a same-layer wire!
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_pad_only", "m2", "a", (200, 0, 400, 300));
    pb.add_wire("m2", "a", (350, 0, 600, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        !res.passed,
        "via pad must never be retried as a same-layer wire"
    );
}

#[test]
fn direct_mating_seam_joins_different_instances_but_never_same_instance() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Two distinct instances X1 and X2 abutting along x = 300, y in [0, 300]
    // on an internal net `mid` -> PASSES via direct mating seam!
    let child_left = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_right = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![mk_site("", "m2", &[(300, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&[], &[("X1", &[("p", "mid")]), ("X2", &[("p", "mid")])]);
    let (tree, db) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(
        res.passed,
        "direct mating seam across instances must pass: {:?}",
        res.entries
    );

    // Same coordinates on TWO PINS of the SAME instance X1 (`out` and `inn` abutting
    // along x = 300) -> MUST NOT create a direct mating seam!
    let child_same = mk_iface(
        vec![
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
            ),
            mk_port(
                "inn",
                true,
                vec![mk_site("", "m2", &[(300, 0, 600, 300)], false, vec![])],
            ),
        ],
        vec![],
    );
    let module_same = mk_module(&[], &[("X1", &[("out", "fb"), ("inn", "fb")])]);
    let res_same = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module_same,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_same,
        }],
    });
    assert!(
        !res_same.passed,
        "abutting pins on the same instance must require external parent metal"
    );
}

#[test]
fn finishing_strips_end_pads_notch_fills_and_forwarded_copies_never_attach_or_bridge() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child has two required sites `left` [0, 200]x[0, 300] and `right` [400, 600]x[0, 300].
    // Parent exports `left` via wire W1 [0, 200]x[0, 300], and tries to bridge to `right`
    // using only finishing artifacts or forwarded copies -> MUST FAIL in every case!
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    for (label, add_bridge) in [
        (
            "relaxed_strip",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_RELAXED_STRIP,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }) as Box<dyn Fn(&mut ParentBuilder, u32)>,
        ),
        (
            "end_pad",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_END_PAD,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }),
        ),
        (
            "notch_fill",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_NOTCH_FILL,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }),
        ),
        (
            "forwarded_copy",
            Box::new(|pb: &mut ParentBuilder, _w0: u32| {
                pb.add_forwarded_copy("m2", "vdd", (200, 0, 450, 300));
            }),
        ),
    ] {
        let mut pb = ParentBuilder::default();
        let w0 = pb.add_wire("m2", "vdd", (0, 0, 200, 300));
        add_bridge(&mut pb, w0);
        let (tree, db) = pb.finish();
        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            !res.passed,
            "{label} must NEVER supply an attachment or bridge components"
        );
    }

    // Independent parent wire overlapping a forwarded copy at identical coordinates
    // DOES supply a valid feed, AND a G13 widening strip on a legal exported wire
    // survives support checking!
    let mut pb = ParentBuilder::default();
    let w0 = pb.add_wire("m2", "vdd", (0, 0, 600, 300));
    pb.add_forwarded_copy("m2", "vdd", (0, 0, 600, 300));
    pb.add_finishing(
        FinishingKind::FINISHING_RELAXED_STRIP,
        "m2",
        "vdd",
        (0, 300, 600, 350),
        Some(w0),
    );
    let (tree, db) = pb.finish();
    let parent_widened = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(0, 0, 600, 350)], false, vec![])],
        )],
        vec![],
    );
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_widened,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res.passed,
        "genuine parent wire overlapping copy + widened export must pass: {:?}",
        res.entries
    );
}

// ===========================================================================
// 5. Policy, Terminal, Export/Union, `can_leave_open`, and `no_connect()` Tests
// ===========================================================================

#[test]
fn through_site_feedback_isolated_strap_and_isolated_sibling_branch() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Two separate loads (M1.g and M2.g) on opposite ends of a through site -> PASSES!
    let child_through = mk_iface(
        vec![mk_port(
            "s",
            true,
            vec![mk_site("", "m2", &[(0, 0, 1000, 300)], false, vec![])],
        )],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_terminal("t1", &["M1.g"], "m2", "sig", (-200, 0, 100, 300));
    pb.add_terminal("t2", &["M2.g"], "m2", "sig", (900, 0, 1200, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("s", "sig")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_through,
        }],
    });
    assert!(
        res.passed,
        "two loads bridged through one site must pass: {:?}",
        res.entries
    );

    // (b) Feedback on one occurrence (X.out -> X.inn) on an internal net -> PASSES!
    let child_fb = mk_iface(
        vec![
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
            ),
            mk_port(
                "inn",
                true,
                vec![mk_site("", "m2", &[(600, 0, 900, 300)], false, vec![])],
            ),
        ],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "fb", (0, 0, 900, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("out", "fb"), ("inn", "fb")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_fb,
        }],
    });
    assert!(
        res.passed,
        "feedback X.out -> X.inn must pass without a third endpoint: {:?}",
        res.entries
    );

    // (c) Lone strap joining two required sites of ONE pin on an internal net -> FAILS
    //     distinct_endpoint check!
    let child_busy = mk_iface(
        vec![mk_port(
            "busy",
            false,
            vec![
                mk_site("top", "m2", &[(0, 400, 300, 700)], false, vec![]),
                mk_site("bot", "m2", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "busy",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["top", "bot"],
        )],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "n_busy", (0, 0, 300, 700));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("busy", "n_busy")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_busy,
        }],
    });
    assert!(
        !res.passed,
        "lone strap on one pin on an internal net must fail"
    );
    assert!(
        res.entries
            .iter()
            .any(|e| { e.diagnostics.iter().any(|d| d.rule == "distinct_endpoint") })
    );

    // (d) Two siblings with isolated lower branch: X1.top & X2.top tied to receiver,
    //     X1.bot tied ONLY to X2.bot -> FAILS (not on one common network)!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "n_busy", (0, 400, 900, 700)); // joins X1.top and X2.top
    pb.add_terminal("rx", &["M1.g"], "m2", "n_busy", (800, 400, 1100, 700));
    pb.add_wire("m2", "n_busy", (0, 0, 900, 300)); // isolated strap between X1.bot and X2.bot!
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(
            &[],
            &[("X1", &[("busy", "n_busy")]), ("X2", &[("busy", "n_busy")])],
        ),
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_busy,
            },
            PlacedChildInput {
                instance: "X2",
                transform: Transform::checked(600, 0, 0, false).unwrap(),
                interface: &child_busy,
            },
        ],
    });
    assert!(!res.passed, "isolated sibling lower branch must fail");
}

#[test]
fn partial_ground_export_counterexample_bridged_pass_and_bank_all_sites() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child requires both `left` and `right` on `vss`.
    let child = mk_iface(
        vec![mk_port(
            "vss",
            false,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let module = mk_module(&["vss"], &[("X1", &[("vss", "vss")])]);

    // Wrapper exports `A` (at left) and `B` (at right) under `any_of = ["A", "B"]`
    // WITHOUT an internal bridge -> FAILS with concrete counterexample `[vss:A]` / `X1.vss:right`!
    let parent_any = mk_iface(
        vec![mk_port(
            "vss",
            false,
            vec![
                mk_site(
                    "A",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "vss", "left")],
                ),
                mk_site(
                    "B",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "vss", "right")],
                ),
            ],
        )],
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["A", "B"],
        )],
    );
    let (tree_empty, db_empty) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res.passed);
    assert_eq!(res.derived_can_leave_open.get("vss"), Some(&false));
    let ce = res
        .entries
        .iter()
        .find_map(|e| e.counterexample.as_option())
        .expect("must emit counterexample");
    assert!(!ce.connected_sites.is_empty());
    assert!(!ce.unfed_branches.is_empty());
    assert!(ce.description.contains("X1.vss"));
    assert!(ce.description.contains("any_of"));

    // Strengthening wrapper policy to `all_of = ["A", "B"]` -> PASSES, and
    // `can_leave_open` remains `false` (still depends on next parent!).
    let parent_all = mk_iface(
        parent_any.ports.clone(),
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["A", "B"],
        )],
    );
    let res_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_all,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_all.passed,
        "all_of [A, B] must pass: {:?}",
        res_all.entries
    );
    assert_eq!(res_all.derived_can_leave_open.get("vss"), Some(&false));

    // Bridging `left` and `right` on parent metal -> now `any_of = ["A", "B"]` PASSES
    // AND `can_leave_open` becomes `true`!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "vss", (0, 0, 800, 300));
    let (tree_bridged, db_bridged) = pb.finish();
    let res_bridged = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any,
        tree: &tree_bridged,
        pdk: &pdk,
        drawing_bindings: &db_bridged,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_bridged.passed,
        "bridged any_of must pass: {:?}",
        res_bridged.entries
    );
    assert_eq!(res_bridged.derived_can_leave_open.get("vss"), Some(&true));

    // Bank with 8 bits (one choice per bit via `all_of`): fast singleton index.
    let bit_keys: Vec<String> = (0..8).map(|i| format!("b{i}")).collect();
    let child_sites: Vec<Site> = (0..8)
        .map(|i| {
            mk_site(
                &bit_keys[i],
                "m2",
                &[(i as i64 * 400, 0, i as i64 * 400 + 200, 300)],
                false,
                vec![],
            )
        })
        .collect();
    let child_bank = mk_iface(
        vec![mk_port("bus", false, child_sites)],
        vec![Requirement {
            port: "bus".to_string(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: bit_keys.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let parent_bank_sites: Vec<Site> = (0..8)
        .map(|i| {
            mk_site(
                &bit_keys[i],
                "m2",
                &[(i as i64 * 400, 0, i as i64 * 400 + 200, 300)],
                false,
                vec![("X1", "bus", &bit_keys[i])],
            )
        })
        .collect();
    let parent_bank = mk_iface(
        vec![mk_port("bus", false, parent_bank_sites)],
        vec![Requirement {
            port: "bus".to_string(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: bit_keys.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let res_bank = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_bank,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["bus"], &[("X1", &[("bus", "bus")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_bank,
        }],
    });
    assert!(
        res_bank.passed,
        "8-bit bank must pass: {:?}",
        res_bank.entries
    );
}

#[test]
fn split_transistor_fingers_capacitor_units_bare_tap_and_guard_ring() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child offers `any_of = ["left", "right"]` (internally connected inside X).
    let child = mk_iface(
        vec![mk_port(
            "s",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "s",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "s",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("X1", "s", "left")],
            )],
        )],
        vec![],
    );
    let module = mk_module(&["s"], &[("X1", &[("s", "s")])]);

    // (a) Two split source islands of `M1.s` attached to opposite sites `left` and
    //     `right`, exporting only `left` -> FAILS (second island unreached externally)!
    for (label, ep1, ep2) in [
        ("split_mosfet_fingers", "M1.s", "M1.s"),
        ("capacitor_units", "C1.a", "C1.a"),
        ("mosfet_plus_bare_tap", "M1.s", "tap:0"),
        ("guard_ring_pair", "tap:ring", "tap:ring"),
    ] {
        let mut pb = ParentBuilder::default();
        pb.add_terminal("p1", &[ep1], "m2", "s", (0, 0, 200, 300));
        pb.add_terminal("p2", &[ep2], "m2", "s", (600, 0, 800, 300));
        let (tree, db) = pb.finish();
        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            !res.passed,
            "{label}: unbridged second terminal piece must fail"
        );

        // Route both branches together -> PASSES!
        let mut pb_ok = ParentBuilder::default();
        pb_ok.add_terminal("p1", &[ep1], "m2", "s", (0, 0, 200, 300));
        pb_ok.add_terminal("p2", &[ep2], "m2", "s", (600, 0, 800, 300));
        pb_ok.add_wire("m2", "s", (0, 0, 800, 300));
        let (tree_ok, db_ok) = pb_ok.finish();
        let res_ok = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree_ok,
            pdk: &pdk,
            drawing_bindings: &db_ok,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            res_ok.passed,
            "{label}: bridged branches must pass: {:?}",
            res_ok.entries
        );
    }

    // (b) Subdividing one tap `tap:0` into two touching pieces counts as ONE
    //     logical endpoint, so an internal net with ONLY `tap:0` + `X1.s` works (2
    //     endpoints), whereas two touching pieces of `tap:0` alone never invent a
    //     second endpoint.
    let mut pb_tap = ParentBuilder::default();
    pb_tap.add_terminal("tap_a", &["tap:0"], "m2", "n", (0, 0, 100, 300));
    pb_tap.add_terminal("tap_b", &["tap:0"], "m2", "n", (100, 0, 200, 300));
    let (tree_tap, db_tap) = pb_tap.finish();
    let res_tap = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_tap,
        pdk: &pdk,
        drawing_bindings: &db_tap,
        top_module: &mk_module(&[], &[("X1", &[("s", "n")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_tap.passed,
        "subdivided tap + child pin has 2 distinct endpoints: {:?}",
        res_tap.entries
    );
}

#[test]
fn export_union_rejects_unbridged_adjacent_sites_and_cross_layer_gap() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Two adjacent sites of ONE child forming a rectangle [0, 600]x[0, 300] on m2.
    let child_adj = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![
                mk_site("a", "m2", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("b", "m2", &[(300, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let parent_union = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 600, 300)],
                false,
                vec![("X1", "p", "a"), ("X1", "p", "b")],
            )],
        )],
        vec![],
    );
    let module = mk_module(&["p"], &[("X1", &[("p", "p")])]);

    // (a) No external join -> REJECTED (`export_union`), naming both operands!
    let (tree, db) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_adj,
        }],
    });
    assert!(
        !res.passed,
        "unbridged union across two child sites must fail"
    );
    assert!(res.entries.iter().any(|e| {
        e.diagnostics.iter().any(|d| {
            d.rule == "export_union" && d.message.contains("X1.p:a") && d.message.contains("X1.p:b")
        })
    }));

    // (b) External m3 bridge via two valid via2 landings -> adjacent m2 union PASSES!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "p", (0, 0, 600, 300));
    pb.add_via_pad("v_a", "m2", "p", (50, 80, 250, 220));
    pb.add_via_cut("v_a", "via2", "p", (100, 100, 200, 200));
    pb.add_via_pad("v_a", "m3", "p", (50, 80, 250, 220));
    pb.add_via_pad("v_b", "m2", "p", (350, 80, 550, 220));
    pb.add_via_cut("v_b", "via2", "p", (400, 100, 500, 200));
    pb.add_via_pad("v_b", "m3", "p", (350, 80, 550, 220));
    let (tree_br, db_br) = pb.finish();
    let res_br = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_br,
        pdk: &pdk,
        drawing_bindings: &db_br,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_adj,
        }],
    });
    assert!(
        res_br.passed,
        "externally bridged adjacent union must pass: {:?}",
        res_br.entries
    );

    // (c) External m3 bridge across a GAP on m2 ([200, 300] missing on m2) -> REJECTED
    //     (`export_gap`: another layer's bridge cannot fill an m2 gap!).
    let child_gap = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![
                mk_site("a", "m2", &[(0, 0, 260, 300)], false, vec![]),
                mk_site("b", "m2", &[(340, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let mut pb_gap = ParentBuilder::default();
    pb_gap.add_wire("m3", "p", (0, 0, 600, 300));
    pb_gap.add_via_pad("v_a", "m2", "p", (30, 80, 230, 220));
    pb_gap.add_via_cut("v_a", "via2", "p", (80, 100, 180, 200));
    pb_gap.add_via_pad("v_a", "m3", "p", (30, 80, 230, 220));
    pb_gap.add_via_pad("v_b", "m2", "p", (370, 80, 570, 220));
    pb_gap.add_via_cut("v_b", "via2", "p", (420, 100, 520, 200));
    pb_gap.add_via_pad("v_b", "m3", "p", (370, 80, 570, 220));
    let (tree_gap, db_gap) = pb_gap.finish();
    let res_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_gap,
        pdk: &pdk,
        drawing_bindings: &db_gap,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_gap,
        }],
    });
    assert!(
        !res_gap.passed,
        "m3 bridge cannot fill a gap in an advertised m2 site"
    );
    assert!(
        res_gap
            .entries
            .iter()
            .any(|e| { e.diagnostics.iter().any(|d| d.rule == "export_gap") })
    );
}

#[test]
fn can_leave_open_through_two_forwards_stranding_receiver_and_no_connect_enforcement() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Leaf output `out` has two required sites `a` and `b` connected locally inside
    // leaf -> derived `can_leave_open = true`.
    let mut pb_leaf = ParentBuilder::default();
    pb_leaf.add_terminal("drv", &["M1.d"], "m2", "out", (0, 0, 200, 300));
    pb_leaf.add_wire("m2", "out", (0, 0, 800, 300));
    let (tree_leaf, db_leaf) = pb_leaf.finish();
    let mut leaf = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site("a", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("b", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "out",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let res_leaf = check_external_wiring(&ExternalWiringInput {
        candidate: &leaf,
        tree: &tree_leaf,
        pdk: &pdk,
        drawing_bindings: &db_leaf,
        top_module: &mk_module(&["out"], &[]),
        open_pins: &BTreeSet::new(),
        placed_children: &[],
    });
    assert!(res_leaf.passed);
    assert_eq!(res_leaf.derived_can_leave_open.get("out"), Some(&true));
    leaf.ports[0].can_leave_open = true;

    // Wrapper 1 forwards `X1.out` transparently via `WholeForward` -> inherits
    // `can_leave_open = true` even without a parent strap joining `a` and `b`!
    let (tree_empty, db_empty) = ParentBuilder::default().finish();
    let mut w1 = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "out", "a")],
                ),
                mk_site(
                    "b",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "out", "b")],
                ),
            ],
        )],
        vec![mk_whole_forward("out", "X1", "out", &["a", "b"])],
    );
    let res_w1 = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["out"], &[("X1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &leaf,
        }],
    });
    assert!(
        res_w1.passed,
        "wrapper 1 whole forward must pass: {:?}",
        res_w1.entries
    );
    assert_eq!(res_w1.derived_can_leave_open.get("out"), Some(&true));
    w1.ports[0].can_leave_open = true;

    // Wrapper 2 forwards `W1.out` transparently a second time -> STILL inherits
    // `can_leave_open = true`!
    let mut w2 = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("W1", "out", "a")],
                ),
                mk_site(
                    "b",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("W1", "out", "b")],
                ),
            ],
        )],
        vec![mk_whole_forward("out", "W1", "out", &["a", "b"])],
    );
    let res_w2 = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["out"], &[("W1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1,
        }],
    });
    assert!(res_w2.passed);
    assert_eq!(res_w2.derived_can_leave_open.get("out"), Some(&true));
    w2.ports[0].can_leave_open = true;

    // Grandparent leaves `W2.out` open via `no_connect()` -> PASSES (`DELIBERATELY_UNUSED`)!
    let mut open_w2 = BTreeSet::new();
    open_w2.insert(("W2".to_string(), "out".to_string()));
    let res_gp_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&[], &[("W2", &[("out", "W2.out")])]),
        open_pins: &open_w2,
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_ok.passed,
        "no_connect() on can_leave_open=true must pass: {:?}",
        res_gp_ok.entries
    );
    assert!(res_gp_ok.entries.iter().any(|e| {
        e.status
            == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED)
    }));

    // Now add a local receiver (`M1.g`) in Wrapper 1 on branch `a` only:
    // the sole-child-pin shortcut NO LONGER applies -> `can_leave_open = false`!
    let mut pb_rx = ParentBuilder::default();
    pb_rx.add_terminal("rx", &["M1.g"], "m2", "out", (0, 0, 200, 300));
    let (tree_rx, db_rx) = pb_rx.finish();
    let res_w1_rx = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_rx,
        pdk: &pdk,
        drawing_bindings: &db_rx,
        top_module: &mk_module(&["out"], &[("X1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &leaf,
        }],
    });
    assert!(
        res_w1_rx.passed,
        "connected use remains valid: {:?}",
        res_w1_rx.entries
    );
    assert_eq!(
        res_w1_rx.derived_can_leave_open.get("out"),
        Some(&false),
        "adding a local receiver without strapping both sites sets can_leave_open=false"
    );

    // Leaving that wrapper port (`can_leave_open = false`) open via `no_connect()`
    // in the grandparent MUST BE REJECTED!
    let mut w1_needs_parent = w1.clone();
    w1_needs_parent.ports[0].can_leave_open = false;
    let mut open_w1 = BTreeSet::new();
    open_w1.insert(("W1".to_string(), "out".to_string()));
    let res_gp_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&[], &[("W1", &[("out", "W1.out")])]),
        open_pins: &open_w1,
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1_needs_parent,
        }],
    });
    assert!(
        !res_gp_bad.passed,
        "no_connect() on can_leave_open=false must fail"
    );
    assert!(res_gp_bad.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.diagnostics.iter().any(|d| d.rule == "no_connect")
    }));

    // Conversely, a lone strap joining both sites of `W1` (which has
    // `can_leave_open = false`) on an exported port derives `can_leave_open = true`
    // because the open test deliberately omits the distinct-endpoint test!
    let mut pb_strap = ParentBuilder::default();
    pb_strap.add_wire("m2", "out", (0, 0, 800, 300));
    let (tree_strap, db_strap) = pb_strap.finish();
    let res_strapped = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_strap,
        pdk: &pdk,
        drawing_bindings: &db_strap,
        top_module: &mk_module(&["out"], &[("W1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1_needs_parent,
        }],
    });
    assert!(res_strapped.passed);
    assert_eq!(res_strapped.derived_can_leave_open.get("out"), Some(&true));
}

#[test]
fn corner_only_contact_does_not_bridge_parent_wires_while_positive_edge_overlap_does() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child has two `all_of` sites along a continuous M4 rail region; parent
    // routes two separate M4 wires meeting ONLY at corner `(0, 1880)` and
    // exports only the first wire.
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(-4930, 1600, 0, 1880)], false, vec![]),
                mk_site("right", "m4", &[(0, 1880, 4930, 2160)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m4", &[(-4930, 1600, 0, 1880)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // 1. Corner-only contact at `(0, 1880)` must NOT bridge the two wires.
    let mut pb_corner = ParentBuilder::default();
    pb_corner.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_corner.add_wire("m4", "vdd", (0, 1880, 4930, 2160));
    let (tree_corner, db_corner) = pb_corner.finish();
    let res_corner = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_corner,
        pdk: &pdk,
        drawing_bindings: &db_corner,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        !res_corner.passed,
        "corner-only contact at (0, 1880) must not bridge parent wires"
    );
    assert_eq!(res_corner.derived_can_leave_open.get("vdd"), Some(&false));
    assert!(
        res_corner.entries.iter().any(|e| {
            e.counterexample
                .as_option()
                .is_some_and(|ce| ce.unfed_branches.iter().any(|b| b.contains("X1.vdd:right")))
        }),
        "expected X1.vdd:right to remain unfed, got: {:?}",
        res_corner.entries
    );

    // 2. Positive-length horizontal edge overlap (`x in [-10, 0]` along `y = 1880`) DOES bridge.
    let mut pb_horiz = ParentBuilder::default();
    pb_horiz.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_horiz.add_wire("m4", "vdd", (-10, 1880, 4930, 2160));
    let (tree_horiz, db_horiz) = pb_horiz.finish();
    let res_horiz = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_horiz,
        pdk: &pdk,
        drawing_bindings: &db_horiz,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_horiz.passed,
        "positive horizontal edge overlap must bridge parent wires: {:?}",
        res_horiz.entries
    );
    assert_eq!(res_horiz.derived_can_leave_open.get("vdd"), Some(&true));

    // 3. Positive-length vertical edge overlap (`y in [1870, 1880]` along `x = 0`) DOES bridge.
    let mut pb_vert = ParentBuilder::default();
    pb_vert.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_vert.add_wire("m4", "vdd", (0, 1870, 4930, 2160));
    let (tree_vert, db_vert) = pb_vert.finish();
    let res_vert = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_vert,
        pdk: &pdk,
        drawing_bindings: &db_vert,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_vert.passed,
        "positive vertical edge overlap must bridge parent wires: {:?}",
        res_vert.entries
    );
    assert_eq!(res_vert.derived_can_leave_open.get("vdd"), Some(&true));
}

#[test]
fn whole_forward_preserves_any_of_and_all_of_choices_across_hierarchy() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();
    let (tree_empty, db_empty) = ParentBuilder::default().finish();

    let apply_resolved = |iface: &mut PhysicalInterface, res: &ExternalWiringResult| {
        for port in &mut iface.ports {
            if let Some(&open) = res.derived_can_leave_open.get(&port.name) {
                port.can_leave_open = open;
            }
        }
        for req in &mut iface.requirements {
            if let Some(requirement::Kind::WholeForward(fwd)) = &mut req.kind
                && let Some(resolved) = res.resolved_whole_forwards.get(&req.port)
            {
                fwd.resolved_connects = resolved.clone();
            }
        }
    };

    // 1. Child with `any_of = ["left", "right"]` forwarded through two nested
    //    transparent `WholeForward` wrappers into a grandparent.
    let child_any = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );

    let mut w1 = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site(
                    "left",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "y", "left")],
                ),
                mk_site(
                    "right",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "y", "right")],
                ),
            ],
        )],
        vec![mk_whole_forward("y", "X1", "y", &["left", "right"])],
    );
    let res_w1 = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(res_w1.passed, "wrapper 1 must pass: {:?}", res_w1.entries);
    assert_eq!(
        res_w1.resolved_whole_forwards.get("y"),
        Some(&vec![ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
            site_keys: vec!["left".to_string(), "right".to_string()],
            ..Default::default()
        }])
    );
    apply_resolved(&mut w1, &res_w1);

    let mut w2 = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site(
                    "left",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("W1", "y", "left")],
                ),
                mk_site(
                    "right",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("W1", "y", "right")],
                ),
            ],
        )],
        vec![mk_whole_forward("y", "W1", "y", &["left", "right"])],
    );
    let res_w2 = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1,
        }],
    });
    assert!(res_w2.passed, "wrapper 2 must pass: {:?}", res_w2.entries);
    apply_resolved(&mut w2, &res_w2);

    // Grandparent exporting ONLY `left` -> PASSES!
    let gp_left = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("W2", "y", "left")],
            )],
        )],
        vec![],
    );
    let res_gp_left = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_left,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_left.passed,
        "grandparent feeding only left of whole-forwarded any_of must pass: {:?}",
        res_gp_left.entries
    );

    // Grandparent exporting ONLY `right` -> PASSES!
    let gp_right = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(600, 0, 800, 300)],
                false,
                vec![("W2", "y", "right")],
            )],
        )],
        vec![],
    );
    let res_gp_right = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_right,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_right.passed,
        "grandparent feeding only right of whole-forwarded any_of must pass: {:?}",
        res_gp_right.entries
    );

    // Grandparent feeding NEITHER `left` nor `right` -> FAILS!
    let mut pb_neither = ParentBuilder::default();
    pb_neither.add_wire("m2", "y", (1000, 0, 1200, 300));
    let (tree_neither, db_neither) = pb_neither.finish();
    let gp_neither = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site("", "m2", &[(1000, 0, 1200, 300)], false, vec![])],
        )],
        vec![],
    );
    let res_gp_neither = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_neither,
        tree: &tree_neither,
        pdk: &pdk,
        drawing_bindings: &db_neither,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        !res_gp_neither.passed,
        "grandparent feeding neither site of whole-forwarded any_of must fail"
    );

    // 2. Wrapper with local load on `left` and `WholeForward` over `any_of`:
    //    unbridged -> wrapper FAILS; bridged -> wrapper PASSES and grandparent
    //    feeding only `right` PASSES.
    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_terminal("rx", &["M1.g"], "m2", "y", (0, 0, 200, 300));
    let (tree_unbr, db_unbr) = pb_unbridged.finish();
    let res_unbr = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_unbr,
        pdk: &pdk,
        drawing_bindings: &db_unbr,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_unbr.passed,
        "unbridged local load on left under any_of whole_forward must fail"
    );

    let mut pb_bridged = ParentBuilder::default();
    pb_bridged.add_terminal("rx", &["M1.g"], "m2", "y", (0, 0, 200, 300));
    pb_bridged.add_wire("m2", "y", (0, 0, 800, 300));
    let (tree_br, db_br) = pb_bridged.finish();
    let res_br = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_br,
        pdk: &pdk,
        drawing_bindings: &db_br,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_br.passed,
        "internally bridged local load under any_of whole_forward must pass: {:?}",
        res_br.entries
    );

    // 3. Control: `all_of` child forwarded via `WholeForward` STILL requires both
    //    sites in the grandparent.
    let child_all = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mut w_all = mk_iface(
        w1.ports.clone(),
        vec![mk_whole_forward("y", "X1", "y", &["left", "right"])],
    );
    let res_w_all = check_external_wiring(&ExternalWiringInput {
        candidate: &w_all,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(res_w_all.passed);
    apply_resolved(&mut w_all, &res_w_all);

    let gp_all_left = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("W1", "y", "left")],
            )],
        )],
        vec![],
    );
    let res_gp_all_left = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_all_left,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w_all,
        }],
    });
    assert!(
        !res_gp_all_left.passed,
        "grandparent feeding only left of whole-forwarded all_of must still fail"
    );
}

#[test]
fn private_pass_through_forwarded_copies_preserve_child_site_support_without_bridging() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // 1. Checked child `X1` placed inside a private subcell whose `pass_through`
    //    forwards `a`, `vdd`, `vss` into merged `DrawingBindings.forwarded_copies`
    //    while parent's authored `contact_set` exports omit explicit `site.origins`.
    let child = mk_iface(
        vec![
            mk_port(
                "a",
                true,
                vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
            ),
            mk_port(
                "y",
                true,
                vec![mk_site("", "m2", &[(300, 0, 500, 300)], false, vec![])],
            ),
            mk_port(
                "vdd",
                true,
                vec![mk_site("", "m3", &[(0, 400, 500, 700)], false, vec![])],
            ),
            mk_port(
                "vss",
                true,
                vec![mk_site("", "m3", &[(0, -300, 500, 0)], false, vec![])],
            ),
        ],
        vec![],
    );
    let parent = mk_iface(
        vec![
            mk_port(
                "a",
                false,
                vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
            ),
            mk_port(
                "vdd",
                false,
                vec![mk_site("", "m3", &[(0, 400, 500, 700)], false, vec![])],
            ),
            mk_port(
                "vss",
                false,
                vec![mk_site("", "m3", &[(0, -300, 500, 0)], false, vec![])],
            ),
        ],
        vec![],
    );
    let module = mk_module(
        &["a", "vdd", "vss"],
        &[(
            "X1",
            &[("a", "a"), ("y", "X1.y"), ("vdd", "vdd"), ("vss", "vss")],
        )],
    );
    let mut open_pins = BTreeSet::new();
    open_pins.insert(("X1".to_string(), "y".to_string()));

    let mut pb = ParentBuilder::default();
    pb.add_forwarded_copy_origin(("X1", "a", ""), ("a", ""), "m2", (0, 0, 200, 300));
    pb.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 500, 700));
    pb.add_forwarded_copy_origin(("X1", "vss", ""), ("vss", ""), "m3", (0, -300, 500, 0));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &open_pins,
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res.passed,
        "private pass_through exports backed by merged forwarded_copies must pass: {:?}",
        res.entries
    );

    // 2. Forwarded copies must NEVER bridge two disconnected child sites into
    //    one published union site without a genuine external parent join.
    let child_dual = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m3", &[(0, 400, 300, 700)], false, vec![]),
                mk_site("right", "m3", &[(300, 400, 600, 700)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_union = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m3", &[(0, 400, 600, 700)], false, vec![])],
        )],
        vec![],
    );
    let mod_dual = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_forwarded_copy_origin(
        ("X1", "vdd", "left"),
        ("vdd", ""),
        "m3",
        (0, 400, 300, 700),
    );
    pb_unbridged.add_forwarded_copy_origin(
        ("X1", "vdd", "right"),
        ("vdd", ""),
        "m3",
        (300, 400, 600, 700),
    );
    let (tree_unbr, db_unbr) = pb_unbridged.finish();
    let res_unbr = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_unbr,
        pdk: &pdk,
        drawing_bindings: &db_unbr,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_dual,
        }],
    });
    assert!(
        !res_unbr.passed,
        "forwarded copies across two unbridged child sites must still fail export_union"
    );
    assert!(res_unbr.entries.iter().any(|e| {
        e.diagnostics
            .iter()
            .any(|d| d.rule == "export_union" && d.message.contains("X1.vdd:left"))
    }));

    // 3. Forwarded copy unioned with a genuine abutting parent wire in the same
    //    component passes, while a disconnected wire fails.
    let child_single = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m3", &[(0, 400, 300, 700)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_ext_ok = ParentBuilder::default();
    pb_ext_ok.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 300, 700));
    pb_ext_ok.add_wire("m3", "vdd", (300, 400, 600, 700));
    let (tree_ext_ok, db_ext_ok) = pb_ext_ok.finish();
    let res_ext_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_ext_ok,
        pdk: &pdk,
        drawing_bindings: &db_ext_ok,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_single,
        }],
    });
    assert!(
        res_ext_ok.passed,
        "forwarded copy extended by abutting parent wire must pass: {:?}",
        res_ext_ok.entries
    );

    let mut pb_ext_bad = ParentBuilder::default();
    pb_ext_bad.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 300, 700));
    // Corner-only wire at `(300, 700)` cannot join the forwarded child site.
    pb_ext_bad.add_wire("m3", "vdd", (300, 700, 600, 1000));
    let (tree_ext_bad, db_ext_bad) = pb_ext_bad.finish();
    let res_ext_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_ext_bad,
        pdk: &pdk,
        drawing_bindings: &db_ext_bad,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_single,
        }],
    });
    assert!(
        !res_ext_bad.passed,
        "forwarded copy with uncovered/disconnected extension must fail"
    );
}

#[test]
fn horizontal_facing_end_mating_seam_and_corner_only_exclusion() {
    let pdk = test_pdk(); // m3 min_width_nm = 200.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // Upper child (`X1`) offers a vertical M3 column on `y` reaching its bottom edge y = 500;
    // lower child (`X2`) offers a vertical M3 column on `a` reaching its top edge y = 500.
    let upper_child = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![mk_site("", "m3", &[(100, 500, 400, 1000)], false, vec![])],
        )],
        vec![],
    );
    let make_lower = |x0: i64, x1: i64| {
        mk_iface(
            vec![mk_port(
                "a",
                true,
                vec![mk_site("", "m3", &[(x0, 0, x1, 500)], false, vec![])],
            )],
            vec![],
        )
    };
    let parent_mod = mk_module(&[], &[("X1", &[("y", "mid")]), ("X2", &[("a", "mid")])]);
    let parent_iface = mk_iface(vec![], vec![]);
    let (empty_tree, empty_db) = ParentBuilder::default().finish();

    // 1. Full-width horizontal edge-to-edge meet (`[100, 400]`, 300 nm >= 200 nm) joins X1.y and X2.a.
    let lower_ok = make_lower(100, 400);
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_ok,
            },
        ],
    });
    assert!(
        res_ok.passed,
        "positive-length horizontal mating seam must satisfy internal net: {:?}",
        res_ok.entries
    );
    let mid_entry = res_ok
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:mid")
        .expect("internal mid entry");
    assert_eq!(
        mid_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(
        mid_entry
            .component_paths
            .iter()
            .any(|p| p.nodes == vec!["site:X1.y@m3", "site:X2.a@m3"]),
        "expected direct seam edge path, got {:?}",
        mid_entry.component_paths
    );

    // 2. Corner-only touch at `(400, 500)` (`[400, 700]`) MUST NOT join X1.y and X2.a.
    let lower_corner = make_lower(400, 700);
    let res_corner = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_corner,
            },
        ],
    });
    assert!(
        !res_corner.passed,
        "corner-only contact between child sites must not form a mating seam edge"
    );

    // 3. Narrow horizontal overlap (`[300, 600]` -> shared span 100 nm < 200 nm min_width) MUST fail.
    let lower_narrow = make_lower(300, 600);
    let res_narrow = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_narrow,
            },
        ],
    });
    assert!(
        !res_narrow.passed,
        "horizontal seam narrower than min_width_nm must not join child sites"
    );
}

#[test]
fn flush_continuation_wire_attachment_connects_child_sites_at_half_width_threshold() {
    let pdk = test_pdk(); // m1 min_width_nm = 200.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // Two child strips at exact half-width depth (`w = 400`, `d = 200 = w/2`),
    // where continuation anchors have zero inset so the continued M1 bridge
    // abuts both child sites flush edge-to-edge (`x = 200` and `x = 800`).
    let child_left = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 200, 400)], false, vec![])],
        )],
        vec![],
    );
    let child_right = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(800, 0, 1000, 400)], false, vec![])],
        )],
        vec![],
    );
    let parent_mod = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );
    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(0, 0, 1000, 400)],
                false,
                vec![("X1", "vdd", ""), ("X2", "vdd", "")],
            )],
        )],
        vec![],
    );

    // 1. Flush full-width continued M1 bridge (`[200, 800] x [0, 400]`, zero overlap depth) passes.
    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (200, 0, 800, 400));
    let (tree_ok, db_ok) = pb_ok.finish();
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(
        res_ok.passed,
        "flush zero-inset continued wire at full width must attach both child sites: {:?}",
        res_ok.entries
    );
    assert_eq!(res_ok.derived_can_leave_open.get("vdd"), Some(&true));
    let vdd_entry = res_ok
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("net vdd entry");
    assert_eq!(
        vdd_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
    );
    assert!(
        vdd_entry
            .attachment_events
            .iter()
            .any(|a| a.instance == "X1" && a.port == "vdd" && a.layer == "m1" && a.cut_count == 0)
            && vdd_entry.attachment_events.iter().any(|a| {
                a.instance == "X2" && a.port == "vdd" && a.layer == "m1" && a.cut_count == 0
            }),
        "expected same-layer continuation attachment events for X1 and X2, got {:?}",
        vdd_entry.attachment_events
    );

    // 2. Corner-only continued wire at `(200, 400)` / `(800, 400)` MUST NOT attach.
    let mut pb_bad = ParentBuilder::default();
    pb_bad.add_wire("m1", "vdd", (200, 400, 800, 800));
    let (tree_bad, db_bad) = pb_bad.finish();
    let res_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_bad,
        pdk: &pdk,
        drawing_bindings: &db_bad,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(
        !res_bad.passed,
        "corner-only wire must not attach to child sites"
    );
}

#[test]
fn mixed_explicit_and_forwarded_copy_union_resolves_together() {
    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child_left = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 200, 400)], false, vec![])],
        )],
        vec![],
    );
    let child_right = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(800, 0, 1000, 400)], false, vec![])],
        )],
        vec![],
    );
    let parent_mod = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );

    // Parent exports union of private pass_through copy of X1.vdd (only in
    // `forwarded_copies`, NOT in `site.origins`), an M1 bridge `[200, 800]`,
    // and explicit direct child origin `X2.vdd` (in `site.origins`).
    let mixed_site = mk_site(
        "",
        "m1",
        &[(0, 0, 1000, 400)],
        false,
        vec![("X2", "vdd", "")],
    );
    let parent_iface = mk_iface(vec![mk_port("vdd", false, vec![mixed_site])], vec![]);

    let push_fc = |pb: &mut ParentBuilder| {
        pb.add_forwarded_copy("m1", "vdd", (0, 0, 200, 400));
        pb.db.forwarded_copies.push(ForwardedCopy {
            scope: "sub".to_string(),
            instance: "X1".to_string(),
            child_port: "vdd".to_string(),
            child_site_key: String::new(),
            parent_port: "vdd".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(rect_pb(0, 0, 200, 400)),
            region: MessageField::some(reg(&[(0, 0, 200, 400)]).to_proto()),
            ..Default::default()
        });
    };

    // 1. Bridged mixed-origin union MUST pass.
    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (200, 0, 800, 400));
    push_fc(&mut pb_ok);
    let (tree_ok, db_ok) = pb_ok.finish();
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(
        res_ok.passed,
        "bridged mixed explicit + forwarded-copy union must pass: {:?}",
        res_ok.entries
    );

    // 2. Unbridged mixed-origin union (corner-only wire, no external join)
    //    MUST fail with `export_union` naming BOTH X1.vdd and X2.vdd.
    let mut pb_bad = ParentBuilder::default();
    pb_bad.add_wire("m1", "vdd", (200, 400, 800, 800));
    push_fc(&mut pb_bad);
    let (tree_bad, db_bad) = pb_bad.finish();
    let res_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_bad,
        pdk: &pdk,
        drawing_bindings: &db_bad,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(!res_bad.passed);
    assert!(
        res_bad.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd")
                    && d.message.contains("X2.vdd")
            })
        }),
        "expected export_union naming both X1.vdd and X2.vdd, got {:?}",
        res_bad.entries
    );
}

#[test]
fn component_path_traverses_actual_contacting_strap_not_distant_column() {
    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site(
                "",
                "m1",
                &[(-2655, 1000, -1000, 1400)],
                false,
                vec![],
            )],
        )],
        vec![],
    );
    let parent_mod = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // Vertical M1 column at x = -6565..-6165 (added first so it is `piece_nodes[0]`),
    // horizontal M1 strap at x = -6165..-2655 touching both column and X1.vdd.
    let mut pb = ParentBuilder::default();
    let col_idx = pb.add_wire("m1", "vdd", (-6565, 0, -6165, 2400));
    pb.db.run_contributions[col_idx as usize].run_id = "vdd_col".to_string();
    let strap_idx = pb.add_wire("m1", "vdd", (-6165, 1000, -2655, 1400));
    pb.db.run_contributions[strap_idx as usize].run_id = "vdd_strap_x1".to_string();
    let (tree, db) = pb.finish();

    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-6565, 0, -6165, 2400)], false, vec![])],
        )],
        vec![],
    );

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(res.passed, "expected pass, got {:?}", res.entries);
    let vdd_entry = res
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    assert_eq!(
        vdd_entry.component_paths.len(),
        1,
        "expected one witness path: {:?}",
        vdd_entry.component_paths
    );
    assert_eq!(
        vdd_entry.component_paths[0].nodes,
        vec![
            "wire:vdd_col:m1".to_string(),
            "wire:vdd_strap_x1:m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "path must traverse the horizontal strap rather than inventing a direct column-to-site edge"
    );
}

#[test]
fn failure_diagnostics_populate_declaring_and_using_source_locations() {
    use physical_interface_rust_proto::ledare::{
        PlacedInstanceBinding, SourceHandle, SourceLocation,
    };

    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(0, 0, 200, 400)], false, vec![]),
                mk_site("right", "m4", &[(800, 0, 1000, 400)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_mod = mk_module(&["vdd"], &[("XL", &[("vdd", "vdd")])]);

    let mut pb = ParentBuilder::default();
    pb.add_wire("m4", "vdd", (0, 0, 400, 400));
    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "vdd".to_string(),
        kind: "port".to_string(),
        location: MessageField::some(SourceLocation {
            file: "top.stk.star".to_string(),
            line: 49,
            column: 13,
            end_line: 49,
            end_column: 55,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "XL".to_string(),
        kind: "instance".to_string(),
        location: MessageField::some(SourceLocation {
            file: "top.stk.star".to_string(),
            line: 13,
            column: 1,
            end_line: 13,
            end_column: 1,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.instances.push(PlacedInstanceBinding {
        instance: "XL".to_string(),
        child_target_label: "//pkg:buf".to_string(),
        ..Default::default()
    });

    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m4", &[(0, 0, 400, 400)], false, vec![])],
        )],
        vec![],
    );

    // 1. connect_coverage violation populates both declaring_location and using_location.
    let res_cov = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res_cov.passed);
    let cov_diag = res_cov
        .entries
        .iter()
        .flat_map(|e| e.diagnostics.iter())
        .find(|d| d.rule == "connect_coverage")
        .expect("connect_coverage diagnostic");
    let decl = cov_diag
        .declaring_location
        .as_option()
        .expect("declaring_location");
    let use_loc = cov_diag.using_location.as_option().expect("using_location");
    assert_eq!((decl.file.as_str(), decl.line), ("top.stk.star", 49));
    assert_eq!((use_loc.file.as_str(), use_loc.line), ("top.stk.star", 13));

    // 2. no_connect violation populates both declaring_location and using_location.
    let mut open_pins = BTreeSet::new();
    open_pins.insert(("XL".to_string(), "vdd".to_string()));
    let res_open = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &open_pins,
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res_open.passed);
    let nc_diag = res_open
        .entries
        .iter()
        .flat_map(|e| e.diagnostics.iter())
        .find(|d| d.rule == "no_connect")
        .expect("no_connect diagnostic");
    assert_eq!(
        nc_diag
            .declaring_location
            .as_option()
            .expect("no_connect declaring_location")
            .file,
        "//pkg:buf"
    );
    let nc_use = nc_diag
        .using_location
        .as_option()
        .expect("no_connect using_location");
    assert_eq!((nc_use.file.as_str(), nc_use.line), ("top.stk.star", 13));
}

#[test]
fn composite_wire_site_and_private_site_via_landings_require_genuine_join_support() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // (a) Child site X1.vdd [0, 600]x[0, 300] plus genuinely joined parent/private
    //     extension w_ext [-300, 100]x[0, 300]. Via pad [-200, 200]x[50, 250] and
    //     cut [-50, 50]x[100, 200] straddle the join wholly inside w_ext ∪ X1.vdd -> PASS.
    let child_x1 = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );

    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (-300, 0, 100, 300));
    pb_ok.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_ok.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_ok, db_ok) = pb_ok.finish();
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        res_ok.passed,
        "via landing across genuine wire+site join must pass: {:?}",
        res_ok.entries
    );

    // (b) Same via overhanging past w_ext (w_ext ends at -150 while pad starts at -200) -> FAIL.
    let mut pb_overhang = ParentBuilder::default();
    pb_overhang.add_wire("m1", "vdd", (-150, 0, 100, 300));
    pb_overhang.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_overhang.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_oh, db_oh) = pb_overhang.finish();
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        !res_oh.passed,
        "overhanging composite via landing must fail"
    );

    // (c) Wire touching X1.vdd only along a narrow (< min_width_nm=200) 100 nm edge -> FAIL.
    let mut pb_narrow = ParentBuilder::default();
    pb_narrow.add_wire("m1", "vdd", (-300, 0, 0, 100));
    pb_narrow.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_narrow.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_narrow.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_narrow.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_n, db_n) = pb_narrow.finish();
    let res_n = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_n,
        pdk: &pdk,
        drawing_bindings: &db_n,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        !res_n.passed,
        "composite landing over non-qualifying narrow join must fail"
    );

    // (d) Direct abutting distinct-instance sites X1.vdd [-300, 0] and X2.vdd [0, 300]
    //     with NO wire bridge: fails without PrivateSite, PASSES with verified PrivateSite.
    let child_l = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(-300, 0, 0, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_r = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );
    let mut pb_abut = ParentBuilder::default();
    pb_abut.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_abut.add_via_pad("v_abut", "m1", "vdd", (-200, 50, 200, 250));
    pb_abut.add_via_cut("v_abut", "via1", "vdd", (-50, 100, 50, 200));
    pb_abut.add_via_pad("v_abut", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_abut, mut db_abut) = pb_abut.finish();
    let res_no_priv = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        !res_no_priv.passed,
        "straddling two direct children without a private site or wire must fail"
    );
    db_abut.private_sites.push(PrivateSite {
        scope: "r_buf".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-300, 0, 300, 300)]).to_proto()),
        ..Default::default()
    });
    let res_with_priv = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_with_priv.passed,
        "verified composite private site across genuine mating seam must pass: {:?}",
        res_with_priv.entries
    );

    // (e) Even with a PrivateSite entry, two adjacent sites of the SAME instance X1
    //     without a wire bridge must STILL be rejected.
    let child_same_inst = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![
                mk_site("l", "m1", &[(-300, 0, 0, 300)], false, vec![]),
                mk_site("r", "m1", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["l", "r"],
        )],
    );
    let res_same_inst = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_same_inst,
        }],
    });
    assert!(
        !res_same_inst.passed,
        "private site must not bypass same-instance unbridged site straddle refusal"
    );
}

#[test]
fn repeated_connect_declarations_preserve_distinct_locations_and_partial_witnesses() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child_xl = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m4", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let child_xr = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(800, 0, 1000, 300)], false, vec![]),
                mk_site("right", "m4", &[(1200, 0, 1400, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_mod = mk_module(
        &["vdd"],
        &[("XL", &[("vdd", "vdd")]), ("XR", &[("vdd", "vdd")])],
    );
    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site(
                    "Lleft",
                    "m4",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("XL", "vdd", "left")],
                ),
                mk_site(
                    "Lright",
                    "m4",
                    &[(400, 0, 600, 300)],
                    false,
                    vec![("XL", "vdd", "right")],
                ),
                mk_site(
                    "Rleft",
                    "m4",
                    &[(800, 0, 1000, 300)],
                    false,
                    vec![("XR", "vdd", "left")],
                ),
                mk_site(
                    "Rright",
                    "m4",
                    &[(1200, 0, 1400, 300)],
                    true,
                    vec![("XR", "vdd", "right")],
                ),
            ],
        )],
        vec![
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["Lleft"]),
            mk_connect(
                "vdd",
                ConnectForm::CONNECT_FORM_ANY_OF,
                &["Lright", "Rleft"],
            ),
        ],
    );

    // Join XL.vdd:left and XR.vdd:right on M4 above the other two sites.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m4", "vdd", (0, 200, 200, 600));
    pb.add_wire("m4", "vdd", (0, 400, 1400, 600));
    pb.add_wire("m4", "vdd", (1200, 200, 1400, 600));
    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: physical_interface::connect_source_handle(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["Lleft".to_string()],
        ),
        kind: "connect".to_string(),
        location: MessageField::some(SourceLocation {
            file: "cmp.stk.star".to_string(),
            line: 53,
            column: 13,
            end_line: 53,
            end_column: 47,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: physical_interface::connect_source_handle(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["Lright".to_string(), "Rleft".to_string()],
        ),
        kind: "connect".to_string(),
        location: MessageField::some(SourceLocation {
            file: "cmp.stk.star".to_string(),
            line: 54,
            column: 13,
            end_line: 54,
            end_column: 57,
            ..Default::default()
        }),
        ..Default::default()
    });

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_xl,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_xr,
            },
        ],
    });
    assert!(!res.passed);

    // 1. Both failing diagnostics must point to line 54 (not line 53).
    let failed: Vec<_> = res
        .entries
        .iter()
        .filter(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        })
        .collect();
    assert_eq!(failed.len(), 2, "expected 2 failing choices: {failed:?}");
    for entry in &failed {
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        let decl = diag
            .declaring_location
            .as_option()
            .expect("declaring_location");
        assert_eq!(
            (decl.file.as_str(), decl.line),
            ("cmp.stk.star", 54),
            "failing branch must attribute to the insufficient any_of on line 54"
        );
    }

    // 2. Both satisfied choices (`XL.vdd:left`, `XR.vdd:right`) must remain
    //    reported with non-empty component_paths and covering_requirements.
    let covered: Vec<_> = res
        .entries
        .iter()
        .filter(|e| {
            e.status.as_known()
                == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        })
        .collect();
    assert_eq!(
        covered.len(),
        2,
        "expected 2 covered choices preserved alongside failures: {covered:?}"
    );
    for (inst, sk) in [("XL", "left"), ("XR", "right")] {
        let entry = covered
            .iter()
            .find(|e| e.occurrence_path == inst && e.site_key == sk)
            .unwrap_or_else(|| panic!("missing covered witness for {inst}.vdd:{sk}"));
        assert!(!entry.component_paths.is_empty());
        assert_eq!(
            entry.covering_requirements,
            vec!["connect(\"vdd\", all_of = [\"Lleft\"])".to_string()]
        );
    }
}

#[test]
fn cross_layer_bridged_private_site_via_landing_passes_and_prevents_bootstrapping() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );

    let push_m2_bridge = |pb: &mut ParentBuilder| {
        // Independent single-site vias v1 on `left` and v2 on `right`, joined
        // by an off-rail U-shaped M2 strap (distinct from the parent feed at y in [50, 250]).
        pb.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
        pb.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));

        pb.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
        pb.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
        pb.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));

        pb.add_wire("m2", "vdd", (-550, -300, -350, 250));
        pb.add_wire("m2", "vdd", (-550, -300, 550, -100));
        pb.add_wire("m2", "vdd", (350, -300, 550, 250));
    };

    let push_private_m1_site = |db: &mut DrawingBindings, rects: &[(i64, i64, i64, i64)]| {
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(rects).to_proto()),
            ..Default::default()
        });
    };

    // (a) Cross-layer M2-bridged private M1 site: parent via `v` centered over
    //     the seam between X1.vdd:left and X1.vdd:right PASSES.
    let mut pb_ok = ParentBuilder::default();
    push_m2_bridge(&mut pb_ok);
    pb_ok.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_ok.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_ok.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_ok, mut db_ok) = pb_ok.finish();
    push_private_m1_site(&mut db_ok, &[(-600, 0, 600, 300)]);
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        res_ok.passed,
        "M2-bridged private M1 site via landing must pass: {:?}",
        res_ok.entries
    );
    assert_eq!(res_ok.derived_can_leave_open.get("vdd"), Some(&true));

    // (b) Same private site WITHOUT the M2 strap joining v1 and v2 -> FAILS.
    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
    pb_unbridged.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
    pb_unbridged.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
    pb_unbridged.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_unbridged.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_unbridged.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_unbridged.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_ub, mut db_ub) = pb_unbridged.finish();
    push_private_m1_site(&mut db_ub, &[(-600, 0, 600, 300)]);
    let res_ub = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ub,
        pdk: &pdk,
        drawing_bindings: &db_ub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_ub.passed,
        "unbridged private M1 site must still be rejected"
    );
    assert!(res_ub.entries.iter().any(|e| {
        e.key == "external_wiring:via_landing:vdd:m1:v"
            && e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }));

    // (c) Two unverified straddling vias joined by an M2 wire MUST NOT mutually
    //     bootstrap each other's support.
    let child_tall = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 700)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 700)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mut pb_mutual = ParentBuilder::default();
    pb_mutual.add_wire("m2", "vdd", (-200, 50, 200, 650));
    pb_mutual.add_via_pad("v_a", "m1", "vdd", (-150, 50, 150, 250));
    pb_mutual.add_via_cut("v_a", "via1", "vdd", (-50, 100, 50, 200));
    pb_mutual.add_via_pad("v_a", "m2", "vdd", (-150, 50, 150, 250));
    pb_mutual.add_via_pad("v_b", "m1", "vdd", (-150, 450, 150, 650));
    pb_mutual.add_via_cut("v_b", "via1", "vdd", (-50, 500, 50, 600));
    pb_mutual.add_via_pad("v_b", "m2", "vdd", (-150, 450, 150, 650));
    let (tree_mut, mut db_mut) = pb_mutual.finish();
    push_private_m1_site(&mut db_mut, &[(-600, 0, 600, 700)]);
    let res_mut = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_mut,
        pdk: &pdk,
        drawing_bindings: &db_mut,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_tall,
        }],
    });
    assert!(
        !res_mut.passed,
        "two unverified straddling vias must never mutually bootstrap"
    );
    assert!(
        res_mut
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v_a")
            && res_mut
                .entries
                .iter()
                .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v_b")
    );

    // (d) A single deferred via `v` MUST NOT bootstrap itself via its own M1 pad
    //     touching a left-only wire `w_l` and its own M2 pad touching an M2 wire
    //     coming from `v2` on `right`.
    let mut pb_self = ParentBuilder::default();
    pb_self.add_wire("m1", "vdd", (-600, 0, -100, 300)); // joins X1.left and touches v's M1 pad
    pb_self.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
    pb_self.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
    pb_self.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
    pb_self.add_wire("m2", "vdd", (-200, 50, 550, 250)); // joins v's M2 pad to v2's M2 pad
    pb_self.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_self.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_self.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_self, mut db_self) = pb_self.finish();
    push_private_m1_site(&mut db_self, &[(-600, 0, 600, 300)]);
    let res_self = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_self,
        pdk: &pdk,
        drawing_bindings: &db_self,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_self.passed,
        "deferred via must not bootstrap its own private-site support through its own pads/cuts"
    );
    assert!(
        res_self
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v")
    );
    assert_eq!(
        res_self.derived_can_leave_open.get("vdd"),
        Some(&false),
        "rejected via must not connect X1.vdd:left and X1.vdd:right for can_leave_open"
    );
    assert!(
        res_self.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:vdd:")
                && e.site_key == "left"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "X1.vdd:left must not be reported covered through rejected via `v`: {:?}",
        res_self.entries
    );

    // (e) Overhang, pad-only overlap, finishing strip, and forwarded copy
    //     remain strictly rejected even when the underlying sites are M2-bridged.
    // Overhang past y = 300:
    let mut pb_overhang = ParentBuilder::default();
    push_m2_bridge(&mut pb_overhang);
    pb_overhang.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_pad("v_oh", "m1", "vdd", (-150, 50, 150, 340));
    pb_overhang.add_via_cut("v_oh", "via1", "vdd", (-50, 100, 50, 200));
    pb_overhang.add_via_pad("v_oh", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_oh, mut db_oh) = pb_overhang.finish();
    push_private_m1_site(&mut db_oh, &[(-600, 0, 600, 300)]);
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_oh.passed,
        "overhanging via on bridged private site must fail"
    );

    // Pad-only overlap (no cut on `v_pad_only`):
    let mut pb_pad_only = ParentBuilder::default();
    push_m2_bridge(&mut pb_pad_only);
    pb_pad_only.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_pad_only.add_via_pad("v_pad_only", "m1", "vdd", (-150, 50, 150, 250));
    let (tree_po, mut db_po) = pb_pad_only.finish();
    push_private_m1_site(&mut db_po, &[(-600, 0, 600, 300)]);
    let res_po = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_po,
        pdk: &pdk,
        drawing_bindings: &db_po,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_po.passed,
        "pad-only overlap on bridged private site must fail"
    );

    // Gap between M2-bridged sites filled only by a finishing strip or forwarded copy:
    let child_gap = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, -100, 300)], false, vec![]),
                mk_site("right", "m1", &[(100, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    for use_finishing in [true, false] {
        let mut pb_gap = ParentBuilder::default();
        push_m2_bridge(&mut pb_gap);
        if use_finishing {
            pb_gap.add_finishing(
                FinishingKind::FINISHING_NOTCH_FILL,
                "m1",
                "vdd",
                (-100, 0, 100, 300),
                None,
            );
        } else {
            pb_gap.add_forwarded_copy("m1", "vdd", (-100, 0, 100, 300));
        }
        pb_gap.add_wire("m2", "vdd", (-200, 50, 200, 250));
        pb_gap.add_via_pad("v_gap", "m1", "vdd", (-150, 50, 150, 250));
        pb_gap.add_via_cut("v_gap", "via1", "vdd", (-50, 100, 50, 200));
        pb_gap.add_via_pad("v_gap", "m2", "vdd", (-150, 50, 150, 250));
        let (tree_gap, mut db_gap) = pb_gap.finish();
        push_private_m1_site(&mut db_gap, &[(-600, 0, 600, 300)]);
        let res_gap = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_m2,
            tree: &tree_gap,
            pdk: &pdk,
            drawing_bindings: &db_gap,
            top_module: &mod_one,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_gap,
            }],
        });
        assert!(
            !res_gap.passed,
            "same-layer gap filled only by {} must not verify a private site",
            if use_finishing {
                "finishing strip"
            } else {
                "forwarded copy"
            }
        );
    }
}

#[test]
fn composite_via_landing_emits_physically_accurate_cut_witnesses_and_edges() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Abutting distinct-instance sites X1 [-600, 0]x[0, 300] and X2 [0, 600]x[0, 300]
    //     (no wire), verified PrivateSite [-600, 600]x[0, 300]. Via pad [-50, 450]x[50, 250]
    //     overhangs onto X1 while BOTH via1 cuts lie strictly inside X2.
    let child_l = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(-600, 0, 0, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_r = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-50, 50, 450, 250)], false, vec![])],
        )],
        vec![],
    );

    let mut pb_overhang = ParentBuilder::default();
    let feed_idx = pb_overhang.add_wire("m2", "vdd", (-50, 50, 450, 250));
    pb_overhang.db.run_contributions[feed_idx as usize].run_id = "feed".to_string();
    pb_overhang.add_via_pad("v", "m1", "vdd", (-50, 50, 450, 250));
    pb_overhang.add_via_cut("v", "via1", "vdd", (50, 100, 150, 200));
    pb_overhang.add_via_cut("v", "via1", "vdd", (250, 100, 350, 200));
    pb_overhang.add_via_pad("v", "m2", "vdd", (-50, 50, 450, 250));
    let (tree_oh, mut db_oh) = pb_overhang.finish();
    db_oh.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_oh.passed,
        "composite landing with cuts strictly on X2 must pass: {:?}",
        res_oh.entries
    );
    let vdd_entry = res_oh
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    let x1_cut_events: Vec<_> = vdd_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X1" && a.cut_count > 0)
        .collect();
    assert!(
        x1_cut_events.is_empty(),
        "X1 has zero overlapping cuts and must receive no fabricated cut event: {x1_cut_events:?}"
    );
    let x2_cut_events: Vec<_> = vdd_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X2" && a.cut_count > 0)
        .collect();
    assert_eq!(x2_cut_events.len(), 1);
    assert_eq!(x2_cut_events[0].cut_count, 2);
    assert!(
        x2_cut_events[0]
            .rect
            .as_option()
            .is_some_and(|r| r.x0 >= 0 && r.x1 <= 600),
        "X2 cut attachment rect must lie within X2: {:?}",
        x2_cut_events[0].rect
    );
    // Shortest path to X1 MUST physically traverse X2 and the mating seam, never
    // jumping directly from `via_cut:v:via1` to `site:X1.vdd@m1`.
    let path_to_x1 = vdd_entry
        .component_paths
        .iter()
        .find(|p| p.nodes.last().map(String::as_str) == Some("site:X1.vdd@m1"))
        .expect("component path ending at X1.vdd");
    assert_eq!(
        path_to_x1.nodes,
        vec![
            "wire:feed:m2".to_string(),
            "via_cut:v:via1".to_string(),
            "site:X2.vdd@m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "shortest path to X1 must traverse X2 -> mating seam -> X1"
    );

    // (b) Wire+site composite landing where via pad overhangs onto X1 while ALL
    //     cuts lie strictly inside parent wire `w_vdd`: X1 receives no cut event
    //     and shortest_path traverses `via_cut -> wire:w_vdd:m1 -> site:X1.vdd@m1`.
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_wire_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-350, 50, 50, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_wire = ParentBuilder::default();
    let w_idx = pb_wire.add_wire("m1", "vdd", (-600, 0, 0, 300));
    pb_wire.db.run_contributions[w_idx as usize].run_id = "w_vdd".to_string();
    let f_idx = pb_wire.add_wire("m2", "vdd", (-350, 50, 50, 250));
    pb_wire.db.run_contributions[f_idx as usize].run_id = "feed".to_string();
    pb_wire.add_via_pad("v", "m1", "vdd", (-350, 50, 50, 250));
    pb_wire.add_via_cut("v", "via1", "vdd", (-250, 100, -150, 200));
    pb_wire.add_via_pad("v", "m2", "vdd", (-350, 50, 50, 250));
    let (tree_w, db_w) = pb_wire.finish();
    let res_w = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_wire_m2,
        tree: &tree_w,
        pdk: &pdk,
        drawing_bindings: &db_w,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_r,
        }],
    });
    assert!(
        res_w.passed,
        "wire+site composite landing with cut strictly on w_vdd must pass: {:?}",
        res_w.entries
    );
    let wire_entry = res_w
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    assert!(
        wire_entry
            .attachment_events
            .iter()
            .all(|a| !(a.instance == "X1" && a.cut_count > 0)),
        "X1 must not receive a fabricated cut event when all cuts lie on w_vdd: {:?}",
        wire_entry.attachment_events
    );
    let path_via_wire = wire_entry
        .component_paths
        .iter()
        .find(|p| p.nodes.last().map(String::as_str) == Some("site:X1.vdd@m1"))
        .expect("component path ending at X1.vdd");
    assert_eq!(
        path_via_wire.nodes,
        vec![
            "wire:feed:m2".to_string(),
            "via_cut:v:via1".to_string(),
            "wire:w_vdd:m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "shortest path must traverse via_cut -> w_vdd -> X1"
    );

    // (c) Cut straddling the seam between X1 and X2 plus a second cut strictly
    //     on X2: X1 gets cut_count=1 and direct edge; X2 gets cut_count=2.
    let parent_straddle_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-150, 50, 400, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_strad = ParentBuilder::default();
    let sf_idx = pb_strad.add_wire("m2", "vdd", (-150, 50, 400, 250));
    pb_strad.db.run_contributions[sf_idx as usize].run_id = "feed".to_string();
    pb_strad.add_via_pad("v", "m1", "vdd", (-150, 50, 400, 250));
    pb_strad.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200)); // straddles x = 0
    pb_strad.add_via_cut("v", "via1", "vdd", (200, 100, 300, 200)); // strictly on X2
    pb_strad.add_via_pad("v", "m2", "vdd", (-150, 50, 400, 250));
    let (tree_st, mut db_st) = pb_strad.finish();
    db_st.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_st = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_straddle_m2,
        tree: &tree_st,
        pdk: &pdk,
        drawing_bindings: &db_st,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_st.passed,
        "seam-straddling cut on verified private site must pass: {:?}",
        res_st.entries
    );
    let st_entry = res_st
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    let x1_st: Vec<_> = st_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X1" && a.cut_count > 0)
        .collect();
    let x2_st: Vec<_> = st_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X2" && a.cut_count > 0)
        .collect();
    assert_eq!(x1_st.len(), 1);
    assert_eq!(x1_st[0].cut_count, 1);
    assert_eq!(x2_st.len(), 1);
    assert_eq!(x2_st[0].cut_count, 2);
    assert!(
        st_entry.component_paths.iter().any(|p| {
            p.nodes
                == vec![
                    "wire:feed:m2".to_string(),
                    "via_cut:v:via1".to_string(),
                    "site:X1.vdd@m1".to_string(),
                ]
        }),
        "straddling cut physically overlaps X1 so direct via_cut -> X1 path must exist: {:?}",
        st_entry.component_paths
    );
}

#[test]
fn nested_private_via_and_terminal_diagnostics_normalize_scope_prefix_and_key() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "nested.stk.star".to_string(),
        line,
        column: 5,
        end_line: line,
        end_column: 35,
        ..Default::default()
    };

    for (scope, via_name, expected_key, expected_line) in [
        (
            "outer",
            "outer/v",
            "external_wiring:via_landing:vdd:m1:outer/v",
            36u32,
        ),
        (
            "a/b",
            "a/b/v",
            "external_wiring:via_landing:vdd:m1:a/b/v",
            42u32,
        ),
    ] {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m2", "vdd", (-200, 50, 200, 250));
        pb.add_scoped_via_pad(scope, via_name, "m1", "vdd", (-150, 50, 150, 250));
        pb.add_scoped_via_cut(scope, via_name, "via1", "vdd", (-50, 100, 50, 200));
        pb.add_scoped_via_pad(scope, via_name, "m2", "vdd", (-150, 50, 150, 250));
        let (tree, mut db) = pb.finish();

        // Populate source handles in multiple scopes (including decoys in root
        // and sibling scopes) to ensure exact scope-normalized resolution.
        db.source_handles.push(SourceHandle {
            handle: "X1".to_string(),
            kind: "instance".to_string(),
            scope: format!("{scope}/inner"),
            location: MessageField::some(mk_loc(12)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(99)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: "other".to_string(),
            location: MessageField::some(mk_loc(88)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(expected_line)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "tap_row".to_string(),
            kind: "device".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(11)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "tap_row".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(77)),
            ..Default::default()
        });

        let lookup = LocationLookup::new(&db);
        assert_eq!(
            lookup
                .terminal_use(scope, &format!("{scope}/tap_row"))
                .map(|l| l.line),
            Some(77),
            "terminal_use must strip leading scope prefix before lookup"
        );
        assert_eq!(
            lookup.terminal_use(scope, "tap_row").map(|l| l.line),
            Some(77)
        );

        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_m2,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &mod_one,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_split,
            }],
        });
        assert!(!res.passed);
        let entry = res
            .entries
            .iter()
            .find(|e| e.key == expected_key)
            .unwrap_or_else(|| {
                panic!(
                    "expected non-duplicated via_landing key {expected_key:?}, got {:?}",
                    res.entries.iter().map(|e| &e.key).collect::<Vec<_>>()
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "via_landing")
            .expect("via_landing diagnostic");
        assert_eq!(
            diag.declaring_location.as_option().map(|l| l.line),
            Some(12),
            "declaring_location must point to instance X1"
        );
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "using_location must resolve nested via handle in scope {scope:?}"
        );
    }
}

#[test]
fn private_site_support_is_validated_unconditionally_without_deferred_vias() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child with `any_of = ["left", "right"]` so landing wholly inside `left`
    // satisfies both via landing (no deferred vias!) and connect coverage.
    let child_any = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-550, 50, -250, 250)], false, vec![])],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "private_union.stk.star".to_string(),
        line,
        column: 5,
        end_line: line,
        end_column: 45,
        ..Default::default()
    };

    // (a) Single-site via landing wholly inside `X1.vdd:left`: no via is
    //     deferred, yet `outer/inner`'s unbridged private union MUST FAIL with
    //     `export_union` and scoped declaring/using locations.
    let mut pb_single = ParentBuilder::default();
    pb_single.add_wire("m2", "vdd", (-550, 50, -250, 250));
    pb_single.add_scoped_via_pad("outer", "outer/v", "m1", "vdd", (-500, 50, -300, 250));
    pb_single.add_scoped_via_cut("outer", "outer/v", "via1", "vdd", (-450, 100, -350, 200));
    pb_single.add_scoped_via_pad("outer", "outer/v", "m2", "vdd", (-500, 50, -300, 250));
    let (tree_single, mut db_single) = pb_single.finish();
    db_single.private_sites.push(PrivateSite {
        scope: "outer/inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    db_single.source_handles.push(SourceHandle {
        handle: "vdd".to_string(),
        kind: "port".to_string(),
        scope: "outer/inner".to_string(),
        location: MessageField::some(mk_loc(19)),
        ..Default::default()
    });
    db_single.source_handles.push(SourceHandle {
        handle: "X1".to_string(),
        kind: "instance".to_string(),
        scope: "outer/inner".to_string(),
        location: MessageField::some(mk_loc(12)),
        ..Default::default()
    });

    let res_single = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_single,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_single.passed,
        "unbridged private union must fail even when parent via lands wholly inside one child site"
    );
    assert!(
        res_single
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
        "single-site via landing itself must not trigger via_landing: {:?}",
        res_single.entries
    );
    let ps_entry = res_single
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:private_site:outer/inner:vdd:")
        .unwrap_or_else(|| {
            panic!(
                "missing private_site violation entry in {:?}",
                res_single.entries
            )
        });
    assert_eq!(
        ps_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let ps_diag = ps_entry
        .diagnostics
        .iter()
        .find(|d| d.rule == "export_union")
        .unwrap_or_else(|| panic!("expected export_union diagnostic, got {:?}", ps_entry));
    assert!(
        ps_diag.message.contains("X1.vdd:left") && ps_diag.message.contains("X1.vdd:right"),
        "export_union diagnostic must name both child sites: {}",
        ps_diag.message
    );
    assert_eq!(
        ps_diag.declaring_location.as_option().map(|l| l.line),
        Some(19),
        "declaring_location must point to private port declaration"
    );
    assert_eq!(
        ps_diag.using_location.as_option().map(|l| l.line),
        Some(12),
        "using_location must point to X1 instance placement"
    );

    // (b) Same-layer wire on `left` only (no via at all!) with unbridged private union -> FAIL.
    let mut pb_wire = ParentBuilder::default();
    pb_wire.add_wire("m1", "vdd", (-800, 0, -200, 300));
    let (tree_wire, mut db_wire) = pb_wire.finish();
    db_wire.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-800, 0, -200, 300)], false, vec![])],
        )],
        vec![],
    );
    let res_wire = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_wire,
        pdk: &pdk,
        drawing_bindings: &db_wire,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_wire.passed,
        "unbridged private union with zero vias must fail"
    );
    assert!(
        res_wire
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union")
    );

    // (c) M2-bridged child sites with an M1 gap (filled by nothing, a finishing
    //     strip, a forwarded copy, or a via pad) and NO deferred via -> FAIL with `export_gap`.
    let child_gap = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, -100, 300)], false, vec![]),
                mk_site("right", "m1", &[(100, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    for filler in ["none", "finishing", "forwarded", "via_pad"] {
        let mut pb_gap = ParentBuilder::default();
        // Two single-site vias v1 on left and v2 on right joined on M2.
        pb_gap.add_via_pad("v1", "m1", "vdd", (-550, 50, -350, 250));
        pb_gap.add_via_cut("v1", "via1", "vdd", (-500, 100, -400, 200));
        pb_gap.add_via_pad("v1", "m2", "vdd", (-550, 50, -350, 250));
        pb_gap.add_via_pad("v2", "m1", "vdd", (350, 50, 550, 250));
        pb_gap.add_via_cut("v2", "via1", "vdd", (400, 100, 500, 200));
        pb_gap.add_via_pad("v2", "m2", "vdd", (350, 50, 550, 250));
        pb_gap.add_wire("m2", "vdd", (-550, 50, 550, 250));
        match filler {
            "finishing" => {
                pb_gap.add_finishing(
                    FinishingKind::FINISHING_NOTCH_FILL,
                    "m1",
                    "vdd",
                    (-100, 0, 100, 300),
                    None,
                );
            }
            "forwarded" => {
                pb_gap.add_forwarded_copy("m1", "vdd", (-100, 0, 100, 300));
            }
            "via_pad" => {
                // Separate via wholly inside the empty M1 gap (does not overlap child sites).
                pb_gap.add_via_pad("v_mid", "m1", "vdd", (-100, 0, 100, 300));
                pb_gap.add_via_cut("v_mid", "via1", "vdd", (-40, 100, 40, 200));
                pb_gap.add_via_pad("v_mid", "m2", "vdd", (-100, 50, 100, 250));
            }
            _ => {}
        }
        let (tree_gap, mut db_gap) = pb_gap.finish();
        db_gap.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
            ..Default::default()
        });
        let res_gap = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_m2,
            tree: &tree_gap,
            pdk: &pdk,
            drawing_bindings: &db_gap,
            top_module: &mod_one,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_gap,
            }],
        });
        assert!(
            !res_gap.passed,
            "same-layer M1 gap with filler={filler} must fail private-site validation"
        );
        assert!(
            res_gap
                .entries
                .iter()
                .flat_map(|e| e.diagnostics.iter())
                .any(|d| d.rule == "export_gap"),
            "filler={filler} expected export_gap diagnostic in {:?}",
            res_gap.entries
        );
    }

    // (d) Renamed private port (`ps.port = "local_rail"` vs parent net `"vdd"`):
    //     unbridged union fails (`export_union`), while M2-bridged continuous
    //     union passes cleanly.
    let mut db_renamed_bad = db_single.clone();
    db_renamed_bad.private_sites[0].port = "local_rail".to_string();
    let res_ren_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_renamed_bad,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_ren_bad.passed,
        "renamed unbridged private site must still be matched by overlap and fail"
    );
    assert!(
        res_ren_bad
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union")
    );

    let mut pb_ren_ok = ParentBuilder::default();
    pb_ren_ok.add_via_pad("v1", "m1", "vdd", (-550, 50, -350, 250));
    pb_ren_ok.add_via_cut("v1", "via1", "vdd", (-500, 100, -400, 200));
    pb_ren_ok.add_via_pad("v1", "m2", "vdd", (-550, 50, -350, 250));
    pb_ren_ok.add_via_pad("v2", "m1", "vdd", (350, 50, 550, 250));
    pb_ren_ok.add_via_cut("v2", "via1", "vdd", (400, 100, 500, 200));
    pb_ren_ok.add_via_pad("v2", "m2", "vdd", (350, 50, 550, 250));
    pb_ren_ok.add_wire("m2", "vdd", (-550, 50, 550, 250));
    let (tree_ren_ok, mut db_ren_ok) = pb_ren_ok.finish();
    db_ren_ok.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "local_rail".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_ren_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ren_ok,
        pdk: &pdk,
        drawing_bindings: &db_ren_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_ren_ok.passed,
        "bridged renamed private site must pass: {:?}",
        res_ren_ok.entries
    );

    // (e) Pure parent/subcell wire + native via pad private site (zero placed
    //     child sites, e.g. device-level private subcell) must pass cleanly.
    let mod_leaf = mk_module(&["vdd", "out"], &[]);
    let parent_leaf = mk_iface(
        vec![
            mk_port(
                "vdd",
                true,
                vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
            ),
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 400, 300, 700)], false, vec![])],
            ),
        ],
        vec![],
    );
    let mut pb_leaf = ParentBuilder::default();
    pb_leaf.add_wire("m1", "vdd", (0, 0, 600, 300));
    pb_leaf.add_terminal("t_pmos", &["MP.s"], "diff", "vdd", (50, 50, 250, 250));
    pb_leaf.add_via_cut("c_pmos", "contact", "vdd", (100, 100, 200, 200));
    pb_leaf.add_terminal("t_cap", &["C1.a"], "m1", "out", (0, 400, 300, 700));
    pb_leaf.add_via_cut("native_cap_via", "via1", "out", (100, 500, 200, 600));
    pb_leaf.add_via_pad("native_cap_via", "m2", "out", (0, 400, 300, 700));
    let (tree_leaf, mut db_leaf) = pb_leaf.finish();
    db_leaf.private_sites.push(PrivateSite {
        scope: "core".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    db_leaf.private_sites.push(PrivateSite {
        scope: "core".to_string(),
        port: "out".to_string(),
        site_key: String::new(),
        layer: "m2".to_string(),
        region: MessageField::some(reg(&[(0, 400, 300, 700)]).to_proto()),
        ..Default::default()
    });
    let res_leaf = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_leaf,
        tree: &tree_leaf,
        pdk: &pdk,
        drawing_bindings: &db_leaf,
        top_module: &mod_leaf,
        open_pins: &BTreeSet::new(),
        placed_children: &[],
    });
    assert!(
        res_leaf.passed,
        "pure device-level private subcell wire and native via-pad sites must pass: {:?}",
        res_leaf.entries
    );
}

#[test]
fn terminal_piece_diagnostics_resolve_row_named_and_device_named_owners_across_scopes() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "out_split.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Wire scoped subcell terminals (`receiver/pmos` -> MP.g, `receiver/nmos` -> MN.g)
    // plus an unnamed-row fallback terminal (`owner = "rows"`, `endpoints = ["MD.g"]`)
    // ONLY to `XL.y:left` while exporting `XL.y:right`.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "yl", (0, 0, 300, 600));
    pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
    pb.add_wire("m1", "yl", (0, 400, 1000, 600));

    let push_scoped_term =
        |pb: &mut ParentBuilder, piece_id: &str, scope: &str, owner: &str, ep: &str, x0: i64| {
            let idx = pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            idx
        };

    push_scoped_term(&mut pb, "receiver/t:0", "receiver", "pmos", "MP.g", 100);
    push_scoped_term(&mut pb, "receiver/t:1", "receiver", "nmos", "MN.g", 400);
    push_scoped_term(&mut pb, "t:2", "", "rows", "MD.g", 700);

    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "yl".to_string(),
        kind: "port".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(121)),
        ..Default::default()
    });
    // Decoy root handles with same row names to verify scope resolution.
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(99)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "nmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MD".to_string(),
        kind: "device".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(44)),
        ..Default::default()
    });

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mod_split,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_dual_any,
        }],
    });
    assert!(!res.passed);

    for (endpoint, expected_line) in [("MP.g", 15u32), ("MN.g", 16u32), ("MD.g", 44u32)] {
        let entry = res
            .entries
            .iter()
            .find(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.required_declaration.contains(endpoint)
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing violated coverage entry for `{endpoint}` in {:?}",
                    res.entries
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        assert_eq!(
            diag.declaring_location.as_option().map(|l| l.line),
            Some(121),
            "{endpoint}: declaring_location must point to port(\"yl\", ...)"
        );
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "{endpoint}: using_location must point to exact row declaration line {expected_line}"
        );
    }
}

#[test]
fn passing_exported_net_preserves_distinct_per_choice_witnesses_and_declarations() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child buffer declaring TWO distinct `any_of` choices on `vdd`:
    //   1. any_of = ["left", "bus"]
    //   2. any_of = ["left", "right"]
    let mk_dual_any_child = |x_off: i64| {
        mk_iface(
            vec![mk_port(
                "vdd",
                false,
                vec![
                    mk_site(
                        "bus",
                        "m4",
                        &[(x_off, 400, x_off + 600, 600)],
                        false,
                        vec![],
                    ),
                    mk_site("left", "m3", &[(x_off, 0, x_off + 200, 300)], false, vec![]),
                    mk_site(
                        "right",
                        "m3",
                        &[(x_off + 400, 0, x_off + 600, 300)],
                        false,
                        vec![],
                    ),
                ],
            )],
            vec![
                mk_connect("vdd", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "bus"]),
                mk_connect("vdd", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "right"]),
            ],
        )
    };

    let child_xl = mk_dual_any_child(0);
    let child_xr = mk_dual_any_child(1000);
    let mod_two = mk_module(
        &["vdd"],
        &[("XL", &[("vdd", "vdd")]), ("XR", &[("vdd", "vdd")])],
    );

    // (a) Single parent `vdd` port wired to `XL.vdd:left` and `XR.vdd:left`:
    //     both `any_of` choices per child pass via `left`, AND all 4 per-choice
    //     witness entries must be preserved alongside `external_wiring:net:vdd`.
    let parent_single = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m3", &[(0, 0, 1200, 300)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_single = ParentBuilder::default();
    let bus_idx = pb_single.add_wire("m3", "vdd", (0, 0, 1200, 300));
    pb_single.db.run_contributions[bus_idx as usize].run_id = "vdd_bus".to_string();
    let (tree_single, db_single) = pb_single.finish();

    let res_single = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_single,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_single,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_xl,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_xr,
            },
        ],
    });
    assert!(
        res_single.passed,
        "connecting XL.left and XR.left satisfies all 4 any_of choices: {:?}",
        res_single.entries
    );
    assert!(
        res_single.entries.iter().any(|e| {
            e.key == "external_wiring:net:vdd"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        }),
        "summary external_wiring:net:vdd entry must remain present"
    );
    let cov_single: Vec<&InterfaceCheckEntry> = res_single
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:coverage:vdd:"))
        .collect();
    assert_eq!(
        cov_single.len(),
        4,
        "expected all 4 per-choice coverage witnesses on passing net, got {cov_single:?}"
    );
    for (inst, decl) in [
        ("XL", "XL.vdd requires any_of [\"left\", \"bus\"]"),
        ("XL", "XL.vdd requires any_of [\"left\", \"right\"]"),
        ("XR", "XR.vdd requires any_of [\"left\", \"bus\"]"),
        ("XR", "XR.vdd requires any_of [\"left\", \"right\"]"),
    ] {
        let entry = cov_single
            .iter()
            .find(|e| e.occurrence_path == inst && e.required_declaration == decl)
            .unwrap_or_else(|| {
                panic!("missing per-choice entry for ({inst}, {decl:?}) in {cov_single:?}")
            });
        assert_eq!(
            entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        );
        assert_eq!(entry.port, "vdd");
        assert_eq!(entry.covering_requirements, vec!["port(\"vdd\")"]);
        assert!(
            entry.component_paths.iter().any(|p| {
                p.nodes
                    == vec![
                        "wire:vdd_bus:m3".to_string(),
                        format!("site:{inst}.vdd:left@m3"),
                    ]
            }),
            "expected witness path to {inst}.vdd:left, got {:?}",
            entry.component_paths
        );
    }

    // (b) Two distinct public choices (`A` reaching `XL.vdd:bus` and `B`
    //     reaching `XL.vdd:right`): each per-choice entry records its own
    //     distinct `covering_requirements` and `component_paths`.
    let mod_one = mk_module(&["vdd"], &[("XL", &[("vdd", "vdd")])]);
    let parent_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("A", "m4", &[(0, 400, 600, 600)], false, vec![]),
                mk_site("B", "m3", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["A"]),
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["B"]),
        ],
    );
    let mut pb_split = ParentBuilder::default();
    let wa = pb_split.add_wire("m4", "vdd", (0, 400, 600, 600));
    pb_split.db.run_contributions[wa as usize].run_id = "feed_a".to_string();
    let wb = pb_split.add_wire("m3", "vdd", (400, 0, 600, 300));
    pb_split.db.run_contributions[wb as usize].run_id = "feed_b".to_string();
    let (tree_split, db_split) = pb_split.finish();

    let res_split = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_split,
        tree: &tree_split,
        pdk: &pdk,
        drawing_bindings: &db_split,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_xl,
        }],
    });
    assert!(
        res_split.passed,
        "A -> XL.bus and B -> XL.right must satisfy both any_of choices: {:?}",
        res_split.entries
    );
    let cov_split: Vec<&InterfaceCheckEntry> = res_split
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:coverage:vdd:"))
        .collect();
    assert_eq!(cov_split.len(), 2);

    let bus_choice = cov_split
        .iter()
        .find(|e| e.required_declaration == "XL.vdd requires any_of [\"left\", \"bus\"]")
        .expect("any_of(left, bus) entry");
    assert_eq!(
        bus_choice.covering_requirements,
        vec!["connect(\"vdd\", all_of = [\"A\"])"]
    );
    assert_eq!(bus_choice.component_paths.len(), 1);
    assert_eq!(
        bus_choice.component_paths[0].nodes,
        vec![
            "wire:feed_a:m4".to_string(),
            "site:XL.vdd:bus@m4".to_string()
        ]
    );

    let right_choice = cov_split
        .iter()
        .find(|e| e.required_declaration == "XL.vdd requires any_of [\"left\", \"right\"]")
        .expect("any_of(left, right) entry");
    assert_eq!(
        right_choice.covering_requirements,
        vec!["connect(\"vdd\", all_of = [\"B\"])"]
    );
    assert_eq!(right_choice.component_paths.len(), 1);
    assert_eq!(
        right_choice.component_paths[0].nodes,
        vec![
            "wire:feed_b:m3".to_string(),
            "site:XL.vdd:right@m3".to_string()
        ]
    );
}

#[test]
fn row_name_colliding_with_schematic_device_resolves_to_owning_row_not_device() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "terminal_loc_collision.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Wire `receiver/pmos` (holding `MP`, line 15), `receiver/MP` (NMOS row
    // named `"MP"` holding `MN`, line 16), a dummy gate in `receiver/MP`, and
    // an unnamed-row terminal holding `MN` ONLY to `XL.y:left` while exporting
    // `XL.y:right`.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "yl", (0, 0, 300, 600));
    pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
    pb.add_wire("m1", "yl", (0, 400, 1400, 600));

    let push_scoped_term =
        |pb: &mut ParentBuilder, piece_id: &str, scope: &str, owner: &str, ep: &str, x0: i64| {
            let idx = pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            idx
        };

    push_scoped_term(&mut pb, "receiver/t:0", "receiver", "pmos", "MP.g", 100);
    push_scoped_term(&mut pb, "receiver/t:1", "receiver", "MP", "MN.g", 400);
    push_scoped_term(
        &mut pb,
        "receiver/t:2",
        "receiver",
        "MP",
        "dummy:gate:receiver/MP:yl",
        700,
    );
    push_scoped_term(&mut pb, "receiver/t:3", "receiver", "rows", "MN.s", 1000);

    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "yl".to_string(),
        kind: "port".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(116)),
        ..Default::default()
    });
    // Decoy root row named `"MP"` to verify scope isolation.
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "row".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(99)),
        ..Default::default()
    });
    // PMOS row `"pmos"` at line 15 holds schematic device `"MP"`.
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "device".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    // NMOS row named `"MP"` at line 16 holds schematic device `"MN"`.
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MN".to_string(),
        kind: "device".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });

    let lookup = LocationLookup::new(&db);
    assert_eq!(
        lookup.terminal_use("receiver", "MP").map(|l| l.line),
        Some(16),
        "terminal_use must prefer row namespace (`MP` at line 16) over colliding device (`MP` at line 15)"
    );

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mod_split,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_dual_any,
        }],
    });
    assert!(!res.passed);

    for (endpoint, expected_line) in [
        ("MP.g", 15u32),
        ("MN.g", 16u32),
        ("dummy:gate:receiver/MP:yl", 16u32),
        ("MN.s", 16u32),
    ] {
        let entry = res
            .entries
            .iter()
            .find(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.required_declaration.contains(endpoint)
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing violated coverage entry for `{endpoint}` in {:?}",
                    res.entries
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "{endpoint}: using_location must resolve to line {expected_line}, got {:?}",
            diag.using_location
        );
    }
}

#[test]
fn internal_net_preserves_per_choice_witnesses_and_reports_only_unfed_branches() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let mk_three_site_child = |second_choice: &[&str]| {
        mk_iface(
            vec![mk_port(
                "y",
                false,
                vec![
                    mk_site("bus", "m4", &[(0, 600, 900, 800)], false, vec![]),
                    mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                    mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
                ],
            )],
            vec![
                mk_connect("y", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "bus"]),
                mk_connect("y", ConnectForm::CONNECT_FORM_ANY_OF, second_choice),
            ],
        )
    };

    let mk_loc = |line: u32| SourceLocation {
        file: "internal_choice.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Parent wires `XL.y:left` on internal (non-exported) net `yl` to `MP.g`
    // and `MN.g`, leaving `XL.y:right` and `XL.y:bus` disconnected.
    let build_parent_left_to_rx = || {
        let mut pb = ParentBuilder::default();
        let w_m3 = pb.add_wire("m3", "yl", (0, 0, 300, 500));
        pb.db.run_contributions[w_m3 as usize].run_id = "s_yl_m3".to_string();
        pb.add_via_pad("v_yl", "m1", "yl", (0, 300, 300, 500));
        pb.add_via_cut("v_yl", "via1", "yl", (100, 350, 200, 450));
        pb.add_via_pad("v_yl", "m2", "yl", (0, 300, 300, 500));
        pb.add_via_cut("v_yl", "via2", "yl", (100, 350, 200, 450));
        pb.add_via_pad("v_yl", "m3", "yl", (0, 300, 300, 500));
        let w_m1 = pb.add_wire("m1", "yl", (0, 300, 900, 500));
        pb.db.run_contributions[w_m1 as usize].run_id = "s_yl_m1".to_string();
        pb.add_terminal("t:mp", &["MP.g"], "poly", "yl", (400, 300, 600, 500));
        pb.add_via_cut("c_mp", "contact", "yl", (450, 350, 550, 450));
        pb.db.terminal_pieces.last_mut().unwrap().owner = "pmos".to_string();
        pb.add_terminal("t:mn", &["MN.g"], "poly", "yl", (700, 300, 900, 500));
        pb.add_via_cut("c_mn", "contact", "yl", (750, 350, 850, 450));
        pb.db.terminal_pieces.last_mut().unwrap().owner = "nmos".to_string();
        let (tree, mut db) = pb.finish();
        db.source_handles.push(SourceHandle {
            handle: "XL".to_string(),
            kind: "instance".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(94)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "pmos".to_string(),
            kind: "row".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(15)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "nmos".to_string(),
            kind: "row".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(16)),
            ..Default::default()
        });
        (tree, db)
    };

    let parent_empty = mk_iface(vec![], vec![]);
    let mod_internal = mk_module(&[], &[("XL", &[("y", "yl")])]);

    // (a) Passing internal net: choices `["left", "bus"]` and `["left", "right"]`
    //     both satisfied via `left` -> both child requirement entries appear
    //     independently alongside `external_wiring:internal:yl`.
    let child_pass = mk_three_site_child(&["left", "right"]);
    let (tree_pass, db_pass) = build_parent_left_to_rx();
    let res_pass = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_pass,
        pdk: &pdk,
        drawing_bindings: &db_pass,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_pass,
        }],
    });
    assert!(
        res_pass.passed,
        "internal net wiring XL.y:left to MP.g and MN.g must pass: {:?}",
        res_pass.entries
    );
    let summary_pass = res_pass
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("missing external_wiring:internal:yl");
    assert_eq!(
        summary_pass.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(
        summary_pass
            .component_paths
            .iter()
            .all(|p| p.nodes.len() >= 2),
        "summary paths must not contain trivial 1-node self-paths: {:?}",
        summary_pass.component_paths
    );

    let per_choice_pass: Vec<&InterfaceCheckEntry> = res_pass
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(
        per_choice_pass.len(),
        4,
        "expected 2 child choices + 2 terminal pieces on passing internal net, got {per_choice_pass:?}"
    );
    for expected_decl in [
        "XL.y requires any_of [\"left\", \"bus\"]",
        "XL.y requires any_of [\"left\", \"right\"]",
    ] {
        let entry = per_choice_pass
            .iter()
            .find(|e| e.occurrence_path == "XL" && e.required_declaration == expected_decl)
            .unwrap_or_else(|| {
                panic!("missing passing internal_choice entry for `{expected_decl}` in {per_choice_pass:?}")
            });
        assert_eq!(
            entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
        );
        assert_eq!(entry.port, "yl");
        assert!(entry.site_key.is_empty());
        assert!(
            entry.covering_requirements.is_empty(),
            "internal net witnesses must have empty covering_requirements"
        );
        assert!(
            !entry.attachment_events.is_empty(),
            "internal choice witness must carry attachment_events"
        );
        assert!(
            entry.component_paths.iter().any(|p| {
                p.nodes.first().map(String::as_str) == Some("site:XL.y:left@m3")
                    && p.nodes.len() >= 2
            }),
            "expected non-trivial path from site:XL.y:left@m3 to receiver, got {:?}",
            entry.component_paths
        );
    }

    // (b) Failing internal net: second choice is `["right", "bus"]` (unfed while
    //     `XL.y:left`, `MP.g`, and `MN.g` share the main component).
    let child_fail = mk_three_site_child(&["right", "bus"]);
    let (tree_fail, db_fail) = build_parent_left_to_rx();
    let res_fail = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_fail,
        pdk: &pdk,
        drawing_bindings: &db_fail,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_fail,
        }],
    });
    assert!(
        !res_fail.passed,
        "unfed any_of([right, bus]) on internal net must fail"
    );

    let summary_fail = res_fail
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("missing failed external_wiring:internal:yl");
    assert_eq!(
        summary_fail.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let summary_ce = summary_fail
        .counterexample
        .as_option()
        .expect("summary counterexample");
    assert_eq!(
        summary_ce.unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
        "unfed_branches must exclude connected group (XL.y:left, MP.g, MN.g) and never duplicate XL.y:bus"
    );
    assert!(
        summary_ce.connected_sites.iter().any(|s| s == "XL.y:left")
            && summary_ce
                .connected_sites
                .iter()
                .any(|s| s.contains("MP.g"))
            && summary_ce
                .connected_sites
                .iter()
                .any(|s| s.contains("MN.g")),
        "connected_sites must capture the main connected component: {:?}",
        summary_ce.connected_sites
    );

    let per_choice_fail: Vec<&InterfaceCheckEntry> = res_fail
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(per_choice_fail.len(), 4);

    let sat_choice = per_choice_fail
        .iter()
        .find(|e| e.required_declaration == "XL.y requires any_of [\"left\", \"bus\"]")
        .expect("satisfied any_of(left, bus) choice");
    assert_eq!(
        sat_choice.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(sat_choice.counterexample.as_option().is_none());
    assert!(sat_choice.diagnostics.is_empty());
    assert!(
        sat_choice
            .component_paths
            .iter()
            .any(
                |p| p.nodes.first().map(String::as_str) == Some("site:XL.y:left@m3")
                    && p.nodes.len() >= 2
            ),
        "satisfied choice must preserve witness path: {:?}",
        sat_choice.component_paths
    );

    let bad_choice = per_choice_fail
        .iter()
        .find(|e| e.required_declaration == "XL.y requires any_of [\"right\", \"bus\"]")
        .expect("violated any_of(right, bus) choice");
    assert_eq!(
        bad_choice.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let bad_ce = bad_choice
        .counterexample
        .as_option()
        .expect("violated choice counterexample");
    assert_eq!(
        bad_ce.unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()]
    );
    assert!(
        bad_choice
            .diagnostics
            .iter()
            .any(|d| d.rule == "internal_net_connectivity"
                && d.using_location.as_option().map(|l| l.line) == Some(94)),
        "violated choice must carry internal_net_connectivity diagnostic at XL placement: {:?}",
        bad_choice.diagnostics
    );

    for ep in ["MP.g", "MN.g"] {
        let term_entry = per_choice_fail
            .iter()
            .find(|e| e.required_declaration.contains(ep))
            .unwrap_or_else(|| panic!("missing terminal entry for {ep}"));
        assert_eq!(
            term_entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
            "connected receiver terminal {ep} must be SATISFIED_LOCALLY"
        );
    }

    // (c) Tie-break: `XL.y:left` + `XR.a` (2 distinct endpoints, 2 choices)
    //     beats isolated `XL.y:bus` (1 endpoint, 2 choices).
    let child_rx = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m3", &[(-600, 0, -300, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two_inst = mk_module(&[], &[("XL", &[("y", "yl")]), ("XR", &[("a", "yl")])]);
    let mut pb_tie = ParentBuilder::default();
    pb_tie.add_wire("m3", "yl", (-600, 0, 300, 300));
    let (tree_tie, db_tie) = pb_tie.finish();
    let res_tie = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_tie,
        pdk: &pdk,
        drawing_bindings: &db_tie,
        top_module: &mod_two_inst,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_fail,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_rx,
            },
        ],
    });
    assert!(!res_tie.passed);
    let tie_summary = res_tie
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("tie summary");
    assert_eq!(
        tie_summary
            .counterexample
            .as_option()
            .expect("tie ce")
            .unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
        "multi-endpoint group (XL.y:left + XR.a) must beat single-endpoint XL.y:bus"
    );

    // (d) Completely disconnected internal net (`XL.y` and `XR.a` share no
    //     component): neither choice is falsely marked `SATISFIED_LOCALLY`.
    let child_simple = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![mk_site("", "m3", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let (tree_open, db_open) = ParentBuilder::default().finish();
    let res_open = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_open,
        pdk: &pdk,
        drawing_bindings: &db_open,
        top_module: &mod_two_inst,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_simple,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_rx,
            },
        ],
    });
    assert!(!res_open.passed);
    let open_choices: Vec<&InterfaceCheckEntry> = res_open
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(open_choices.len(), 2);
    assert!(
        open_choices.iter().all(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "completely disconnected endpoints must all be VIOLATED: {open_choices:?}"
    );
    let open_ce = res_open
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .and_then(|e| e.counterexample.as_option())
        .expect("open ce");
    assert!(open_ce.connected_sites.is_empty());
    assert_eq!(
        open_ce.unfed_branches,
        vec!["XL.y".to_string(), "XR.a".to_string()]
    );
}

#[test]
fn private_site_support_ignores_incidental_overlapping_parent_wire_and_rejects_unbridged_union() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_any = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-600, 200, 50, 500)], false, vec![])],
        )],
        vec![],
    );

    // Parent M1 wire feeds `left` (600x100 overlap -> horizontal cross-section
    // 600 nm >= 200 nm) and incidentally clips `right` by 50x100 nm (< 200 nm).
    let build_clipping_parent = || {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m1", "vdd", (-600, 200, 50, 500));
        pb.finish()
    };

    // (a) Unchanged private forwards of `left` and `right`: `right` is wholly
    //     supported by its own child component even though the parent wire
    //     feeding `left` incidentally clips `right` by 50x100 nm -> PASSES.
    let (tree_fwd, mut db_fwd) = build_clipping_parent();
    db_fwd.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "left".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 0, 300)]).to_proto()),
        ..Default::default()
    });
    db_fwd.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_fwd = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_fwd,
        pdk: &pdk,
        drawing_bindings: &db_fwd,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_fwd.passed,
        "incidental 50x100 nm clip by unrelated parent wire must not reject forwarded private \
         site: {:?}",
        res_fwd.entries
    );

    // (b) Pure parent-wire private site wholly backed by the clipping wire
    //     itself (which incidentally clips `X1.vdd:right` by 50x100 nm) -> PASSES.
    let (tree_pw, mut db_pw) = build_clipping_parent();
    db_pw.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 200, 50, 500)]).to_proto()),
        ..Default::default()
    });
    let res_pw = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_pw,
        pdk: &pdk,
        drawing_bindings: &db_pw,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_pw.passed,
        "pure parent-wire private site wholly backed by one component must pass even when \
         clipping an unrelated child site: {:?}",
        res_pw.entries
    );

    // (c) Genuine disconnected private union across `left` and `right` MUST
    //     still fail with `export_union`.
    let (tree_union, mut db_union) = build_clipping_parent();
    db_union.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_union = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union,
        pdk: &pdk,
        drawing_bindings: &db_union,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_union.passed,
        "disconnected private union across left and right must still fail"
    );
    assert!(
        res_union.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd:left")
                    && d.message.contains("X1.vdd:right")
            })
        }),
        "expected export_union naming both child sites in {:?}",
        res_union.entries
    );

    // (d) Private union combining `right` and an unattached parent wire (only
    //     clipping `right` by 50x100 nm) MUST fail with `export_union`.
    let mut pb_unatt = ParentBuilder::default();
    pb_unatt.add_wire("m1", "vdd", (-600, 200, 50, 500));
    let (tree_unatt, mut db_unatt) = pb_unatt.finish();
    db_unatt.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right_plus_wire".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300), (0, 200, 50, 500)]).to_proto()),
        ..Default::default()
    });
    let res_unatt = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_unatt,
        pdk: &pdk,
        drawing_bindings: &db_unatt,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_unatt.passed,
        "private union of child site and unattached clipping wire extending outside child site \
         must fail"
    );
    assert!(
        res_unatt
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union"),
        "expected export_union diagnostic in {:?}",
        res_unatt.entries
    );

    // (e) Private site extending into an uncovered gap beyond `right` while
    //     incidentally clipped by `w` inside `right` MUST fail with `export_gap`
    //     (not falsely blaming `w` for `export_union`).
    let (tree_gap, mut db_gap) = build_clipping_parent();
    db_gap.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right_gap".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 800, 300)]).to_proto()),
        ..Default::default()
    });
    let res_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_gap,
        pdk: &pdk,
        drawing_bindings: &db_gap,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_gap.passed);
    assert!(
        res_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "expected export_gap diagnostic when missing area has no metal in {:?}",
        res_gap.entries
    );
}

#[test]
fn rejected_via_stack_is_excluded_from_coverage_open_status_internal_nets_and_witnesses() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    let build_self_bootstrap = |pb: &mut ParentBuilder| {
        let wl = pb.add_wire("m1", "vdd", (-600, 0, -100, 300));
        pb.db.run_contributions[wl as usize].run_id = "w_left".to_string();
        pb.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
        pb.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
        pb.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
        let wm2 = pb.add_wire("m2", "vdd", (-200, 50, 550, 250));
        pb.db.run_contributions[wm2 as usize].run_id = "w_m2".to_string();
        pb.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
        pb.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
        pb.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    };

    let push_private_m1 = |db: &mut DrawingBindings| {
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
            ..Default::default()
        });
    };

    // (a) Exported net self-bootstrap case: rejected straddling via `v` MUST
    //     NOT make `can_leave_open` true, MUST NOT cover `X1.vdd:left`, and
    //     MUST NOT appear in any witness path.
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_exp = ParentBuilder::default();
    build_self_bootstrap(&mut pb_exp);
    let (tree_exp, mut db_exp) = pb_exp.finish();
    push_private_m1(&mut db_exp);

    let res_exp = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_exp,
        pdk: &pdk,
        drawing_bindings: &db_exp,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(!res_exp.passed);
    assert!(
        res_exp
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v"),
        "expected via_landing violation for `v`"
    );
    assert_eq!(
        res_exp.derived_can_leave_open.get("vdd"),
        Some(&false),
        "rejected via `v` must not connect X1.vdd:left to X1.vdd:right for can_leave_open"
    );
    assert!(
        res_exp
            .entries
            .iter()
            .all(|e| e.key != "external_wiring:net:vdd"),
        "exported net must not emit passing net summary while X1.vdd:left is uncovered: {:?}",
        res_exp.entries
    );
    let left_cov = res_exp
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:coverage:vdd:") && e.site_key == "left")
        .expect("coverage entry for X1.vdd:left");
    assert_eq!(
        left_cov.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "X1.vdd:left must be VIOLATED when only reachable through rejected via `v`"
    );
    assert!(
        left_cov
            .diagnostics
            .iter()
            .any(|d| d.rule == "connect_coverage")
    );
    let right_cov = res_exp
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:coverage:vdd:") && e.site_key == "right")
        .expect("coverage entry for X1.vdd:right");
    assert_eq!(
        right_cov.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT),
        "X1.vdd:right remains genuinely covered via inner/v2"
    );
    assert!(!right_cov.component_paths.is_empty());
    for entry in &res_exp.entries {
        for path in &entry.component_paths {
            assert!(
                path.nodes
                    .iter()
                    .all(|n| !n.starts_with("via_cut:v:") && !n.starts_with("via_pad:v:")),
                "witness path must never traverse rejected via `v`: {:?}",
                path.nodes
            );
        }
    }

    // (b) Internal net with an M2 parent terminal on `w_m2`: `X1.vdd:right` and
    //     the M2 terminal share a verified component via `inner/v2`, while
    //     `X1.vdd:left` is ONLY reachable through rejected via `v` -> internal
    //     net MUST fail (`internal_net_connectivity`), `X1.vdd:left` MUST be
    //     `VIOLATED` (never `SATISFIED_LOCALLY`), and no witness may traverse `v`.
    let parent_empty = mk_iface(vec![], vec![]);
    let mod_internal = mk_module(&[], &[("X1", &[("vdd", "vdd")])]);
    let mut pb_int = ParentBuilder::default();
    build_self_bootstrap(&mut pb_int);
    pb_int.add_terminal("t_cap", &["C1.a"], "m2", "vdd", (-200, 50, 0, 250));
    let (tree_int, mut db_int) = pb_int.finish();
    push_private_m1(&mut db_int);

    let res_int = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_int,
        pdk: &pdk,
        drawing_bindings: &db_int,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(!res_int.passed);
    assert!(
        res_int
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v")
    );
    let int_summary = res_int
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:vdd")
        .expect("internal net summary");
    assert_eq!(
        int_summary.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "internal net must be VIOLATED when X1.vdd:left relies on rejected via `v`: {:?}",
        int_summary
    );
    let int_ce = int_summary
        .counterexample
        .as_option()
        .expect("internal counterexample");
    assert_eq!(int_ce.unfed_branches, vec!["X1.vdd:left".to_string()]);

    let int_left = res_int
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:internal_choice:vdd:") && e.site_key == "left")
        .expect("internal choice for X1.vdd:left");
    assert_eq!(
        int_left.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "X1.vdd:left must not be SATISFIED_LOCALLY through rejected via `v`"
    );
    let int_right = res_int
        .entries
        .iter()
        .find(|e| {
            e.key.starts_with("external_wiring:internal_choice:vdd:") && e.site_key == "right"
        })
        .expect("internal choice for X1.vdd:right");
    assert_eq!(
        int_right.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(!int_right.component_paths.is_empty());
    let int_term = res_int
        .entries
        .iter()
        .find(|e| {
            e.key.starts_with("external_wiring:internal_choice:vdd:")
                && e.required_declaration.contains("C1.a")
        })
        .expect("internal choice for M2 terminal C1.a");
    assert_eq!(
        int_term.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    for entry in &res_int.entries {
        for path in &entry.component_paths {
            assert!(
                path.nodes
                    .iter()
                    .all(|n| !n.starts_with("via_cut:v:") && !n.starts_with("via_pad:v:")),
                "internal witness path must never traverse rejected via `v`: {:?}",
                path.nodes
            );
        }
    }
}

#[test]
fn explicit_row_named_rows_resolves_to_owning_row_and_stays_distinct_from_fallback() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "units_rows_name.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Exercise both single-level (`""`) and nested (`"outer/bank"`) scopes.
    for scope in ["", "outer/bank"] {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m3", "yl", (0, 0, 300, 600));
        pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
        pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
        pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
        pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
        pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
        pb.add_wire("m1", "yl", (0, 400, 1600, 600));

        let push_term = |pb: &mut ParentBuilder,
                         piece_id: &str,
                         owner: &str,
                         fallback_owner: bool,
                         ep: &str,
                         x0: i64| {
            pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            tp.fallback_owner = fallback_owner;
        };

        // 1. C1.a in `upper` (line 133).
        push_term(&mut pb, "t:upper_c1", "upper", false, "C1.a", 100);
        // 2. C1.a in user-declared row literally named `"rows"` (line 139).
        push_term(&mut pb, "t:rows_c1", "rows", false, "C1.a", 400);
        // 3. MD.g in an unnamed native fallback shape (`owner = "rows"`,
        //    `fallback_owner = true`) whose device declaration is at line 44.
        push_term(&mut pb, "t:fallback_md", "rows", true, "MD.g", 700);
        // 4. Dummy gate owned by user row `"rows"` (line 139).
        push_term(
            &mut pb,
            "t:rows_dummy",
            "rows",
            false,
            "dummy:gate:rows:yl",
            1000,
        );
        // 5. Fallback unnamed dummy (`fallback_owner = true`, no schematic device)
        //    must NOT falsely resolve to user row `"rows"` at line 139.
        push_term(
            &mut pb,
            "t:fallback_dummy",
            "rows",
            true,
            "dummy:gate:unowned:yl",
            1300,
        );

        let (tree, mut db) = pb.finish();
        db.source_handles.push(SourceHandle {
            handle: "yl".to_string(),
            kind: "port".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(175)),
            ..Default::default()
        });
        if !scope.is_empty() {
            // Decoy root handles with identical names to verify scope isolation.
            db.source_handles.push(SourceHandle {
                handle: "rows".to_string(),
                kind: "row".to_string(),
                scope: String::new(),
                location: MessageField::some(mk_loc(999)),
                ..Default::default()
            });
            db.source_handles.push(SourceHandle {
                handle: "C1".to_string(),
                kind: "device".to_string(),
                scope: String::new(),
                location: MessageField::some(mk_loc(998)),
                ..Default::default()
            });
        }
        db.source_handles.push(SourceHandle {
            handle: "upper".to_string(),
            kind: "row".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(133)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "C1".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(133)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "rows".to_string(),
            kind: "row".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(139)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "MD".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(44)),
            ..Default::default()
        });

        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_iface,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &mod_split,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_dual_any,
            }],
        });
        assert!(!res.passed);

        for (piece_id, expected_line) in [
            ("t:upper_c1", 133u32),
            ("t:rows_c1", 139u32),
            ("t:fallback_md", 44u32),
            ("t:rows_dummy", 139u32),
            ("t:fallback_dummy", 175u32),
        ] {
            let entry = res
                .entries
                .iter()
                .find(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                        && e.site_key == piece_id
                })
                .unwrap_or_else(|| {
                    panic!(
                        "scope={scope:?}: missing violated coverage entry for `{piece_id}` in {:?}",
                        res.entries
                    )
                });
            let diag = entry
                .diagnostics
                .iter()
                .find(|d| d.rule == "connect_coverage")
                .expect("connect_coverage diagnostic");
            assert_eq!(
                diag.using_location.as_option().map(|l| l.line),
                Some(expected_line),
                "scope={scope:?}, piece={piece_id}: expected using_location line {expected_line}, \
                 got {:?}",
                diag.using_location
            );
        }
    }
}

#[test]
fn invalid_optional_export_preserves_valid_coverage_witnesses_and_blocks_invalid_choice() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child X1 exposes three disconnected M2 sites `a`, `b`, `c`.
    let mk_three_site_child = |req_keys: &[&str]| {
        mk_iface(
            vec![mk_port(
                "p",
                false,
                vec![
                    mk_site("a", "m2", &[(0, 0, 200, 300)], false, vec![]),
                    mk_site(
                        "b",
                        "m2",
                        &[(400, 0, 600, 300)],
                        !req_keys.contains(&"b"),
                        vec![],
                    ),
                    mk_site(
                        "c",
                        "m2",
                        &[(600, 0, 800, 300)],
                        !req_keys.contains(&"c"),
                        vec![],
                    ),
                ],
            )],
            vec![mk_connect("p", ConnectForm::CONNECT_FORM_ALL_OF, req_keys)],
        )
    };
    let module = mk_module(&["p"], &[("X1", &[("p", "p")])]);
    let (tree, db) = ParentBuilder::default().finish();

    // (a) Valid required site `a` forwarded cleanly + invalid optional `extra`
    //     combining disconnected sites `b` and `c`: `extra` fails `export_union`,
    //     while required choice `a`'s coverage witness MUST be preserved!
    let child_a_only = mk_three_site_child(&["a"]);
    let parent_opt_bad = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "p", "a")],
                ),
                mk_site(
                    "extra",
                    "m2",
                    &[(400, 0, 800, 300)],
                    true,
                    vec![("X1", "p", "b"), ("X1", "p", "c")],
                ),
            ],
        )],
        vec![mk_connect("p", ConnectForm::CONNECT_FORM_ALL_OF, &["a"])],
    );
    let res_opt = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_opt_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_a_only,
        }],
    });
    assert!(!res_opt.passed);
    let extra_err = res_opt
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:export:p:extra")
        .expect("export violation for invalid optional site `extra`");
    assert_eq!(
        extra_err.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    assert!(
        extra_err
            .diagnostics
            .iter()
            .any(|d| d.rule == "export_union"
                && d.message.contains("X1.p:b")
                && d.message.contains("X1.p:c"))
    );
    let cov_a = res_opt
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:coverage:p:0" && e.site_key == "a")
        .unwrap_or_else(|| {
            panic!(
                "valid coverage witness for required site `a` was suppressed: {:?}",
                res_opt.entries
            )
        });
    assert_eq!(
        cov_a.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
    );
    assert_eq!(
        cov_a.covering_requirements,
        vec!["connect(\"p\", all_of = [\"a\"])".to_string()]
    );
    assert!(!cov_a.component_paths.is_empty());

    // (b) When X1 also requires `b`, `a`'s coverage witness is still preserved
    //     while `b` fails `connect_coverage` alongside `extra`'s `export_union`.
    let child_ab = mk_three_site_child(&["a", "b"]);
    let res_ab = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_opt_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_ab,
        }],
    });
    assert!(!res_ab.passed);
    assert!(
        res_ab
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:export:p:extra"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED))
    );
    assert!(
        res_ab.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:p:")
                && e.site_key == "a"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
                && !e.component_paths.is_empty()
        }),
        "valid coverage witness for `a` must be preserved alongside failed `b` and `extra`: {:?}",
        res_ab.entries
    );
    assert!(
        res_ab.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:p:")
                && e.site_key == "b"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "uncovered required site `b` must fail connect_coverage: {:?}",
        res_ab.entries
    );
    assert!(
        res_ab
            .entries
            .iter()
            .all(|e| e.key != "external_wiring:net:p")
    );

    // (c) An `any_of` public choice containing an invalid export (`any_of = ["a", "bad"]`)
    //     MUST NOT cover `X1.p:a` (the invalid export cannot shrink `any_of` to `["a"]`).
    let parent_any_bad = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "p", "a")],
                ),
                mk_site(
                    "bad",
                    "m2",
                    &[(400, 0, 800, 300)],
                    false,
                    vec![("X1", "p", "b"), ("X1", "p", "c")],
                ),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["a", "bad"],
        )],
    );
    let res_any_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_a_only,
        }],
    });
    assert!(!res_any_bad.passed);
    let cov_any_a = res_any_bad
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:coverage:p:0" && e.site_key == "a")
        .expect("coverage entry for X1.p:a");
    assert_eq!(
        cov_any_a.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "any_of([a, bad]) with invalid `bad` must NOT falsely cover X1.p:a"
    );
    assert_eq!(
        cov_any_a
            .counterexample
            .as_option()
            .expect("counterexample")
            .connected_sites,
        vec!["p:bad".to_string()]
    );
}

#[test]
fn private_union_and_deferred_via_landing_allow_incidental_overlap_with_unselected_child_site() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let mk_adj_child = |form: ConnectForm| {
        mk_iface(
            vec![mk_port(
                "vdd",
                false,
                vec![
                    mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                    mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
                ],
            )],
            vec![mk_connect("vdd", form, &["left", "right"])],
        )
    };
    let child_any = mk_adj_child(ConnectForm::CONNECT_FORM_ANY_OF);
    let child_all = mk_adj_child(ConnectForm::CONNECT_FORM_ALL_OF);
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // (a) Private `union(left, run(b))` where `b` is genuinely joined to
    //     `X1.vdd:left` (400x130 overlap -> 400 >= 200 nm) and incidentally
    //     clips unselected `X1.vdd:right` by 190x130 nm (< 200 nm in both
    //     dimensions): one verified component covers the entire union -> PASS.
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-400, 170, 190, 500)], false, vec![])],
        )],
        vec![],
    );
    let build_joined_clip = || {
        let mut pb = ParentBuilder::default();
        let w = pb.add_wire("m1", "vdd", (-400, 170, 190, 500));
        pb.db.run_contributions[w as usize].run_id = "b".to_string();
        pb.finish()
    };

    let (tree_union_ok, mut db_union_ok) = build_joined_clip();
    db_union_ok.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 0, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_union_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union_ok,
        pdk: &pdk,
        drawing_bindings: &db_union_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_union_ok.passed,
        "private union(left, run(b)) wholly covered by one verified component must pass even when \
         b incidentally clips unselected X1.vdd:right by 190x130 nm: {:?}",
        res_union_ok.entries
    );

    // (b) Same clipping wire `b` joined to `left`, but private union adds an
    //     empty uncovered gap `(-800, 0, -600, 300)`: MUST fail with
    //     `export_gap` (NOT false `export_union` blaming clipped `right`).
    let (tree_union_gap, mut db_union_gap) = build_joined_clip();
    db_union_gap.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-800, 0, 0, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_union_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union_gap,
        pdk: &pdk,
        drawing_bindings: &db_union_gap,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_union_gap.passed);
    assert!(
        res_union_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "uncovered gap with incidental clip on right must report export_gap, not export_union: \
         {:?}",
        res_union_gap.entries
    );

    // (c) Genuine unbridged private union spanning `left ∪ right ∪ b` (where
    //     NO single verified component covers the whole union) MUST STILL FAIL
    //     with `export_union` naming both `X1.vdd:left` and `X1.vdd:right`.
    let (tree_unbridged, mut db_unbridged) = build_joined_clip();
    db_unbridged.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_unbridged = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_unbridged,
        pdk: &pdk,
        drawing_bindings: &db_unbridged,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_unbridged.passed);
    assert!(
        res_unbridged.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd:left")
                    && d.message.contains("X1.vdd:right")
            })
        }),
        "genuine unbridged private union must still fail export_union naming both operands: {:?}",
        res_unbridged.entries
    );

    // (d) Deferred via landing onto a cross-layer-bridged composite private
    //     site `union(left, b)` that incidentally clips unselected `right`:
    //     - `b` at `(0, 110, 190, 500)` abuts `left` on 190 nm (< 200 nm, NOT
    //       same-layer joined) and clips `right` by 190x190 nm (< 200 nm, NOT
    //       joined to `right`).
    //     - `v1` on `left` and `v_b` on `b` (above `right`) bridge `left` and
    //       `b` on M2 into ONE verified baseline component `C0`, leaving
    //       `right` isolated in `C1`.
    //     - Deferred via `v` lands with pad `(-80, 110, 120, 250)` and cut
    //       `(-30, 130, 70, 230)` straddling `left` and `b` (and overlapping
    //       `right` inside `b`'s clip): MUST PASS on `child_any`, and on
    //       `child_all` MUST NOT falsely bridge `X1.vdd:right` into `C0`!
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-100, 110, 140, 250)], false, vec![])],
        )],
        vec![],
    );
    let build_deferred_clip = |include_right_in_private_site: bool| {
        let mut pb = ParentBuilder::default();
        let wb = pb.add_wire("m1", "vdd", (0, 110, 190, 500));
        pb.db.run_contributions[wb as usize].run_id = "b".to_string();
        // M2 bridge joining `left` and `b` into one baseline component `C0`.
        pb.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
        pb.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_pad("inner", "inner/v_b", "m1", "vdd", (10, 320, 180, 480));
        pb.add_scoped_via_cut("inner", "inner/v_b", "via1", "vdd", (45, 350, 145, 450));
        pb.add_scoped_via_pad("inner", "inner/v_b", "m2", "vdd", (10, 320, 180, 480));
        pb.add_wire("m2", "vdd", (-550, 50, -350, 480));
        pb.add_wire("m2", "vdd", (-550, 320, 180, 480));
        // Outer deferred via `v` landing on `inner`'s private site across x=0.
        let feed = pb.add_wire("m2", "vdd", (-100, 110, 140, 250));
        pb.db.run_contributions[feed as usize].run_id = "feed".to_string();
        pb.add_via_pad("v", "m1", "vdd", (-80, 110, 120, 250));
        pb.add_via_cut("v", "via1", "vdd", (-30, 130, 70, 230));
        pb.add_via_pad("v", "m2", "vdd", (-80, 110, 120, 250));
        let (tree, mut db) = pb.finish();
        let ps_region = if include_right_in_private_site {
            reg(&[(-600, 0, 600, 300), (0, 110, 190, 500)])
        } else {
            reg(&[(-600, 0, 0, 300), (0, 110, 190, 500)])
        };
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(ps_region.to_proto()),
            ..Default::default()
        });
        (tree, db)
    };

    let (tree_def_ok, db_def_ok) = build_deferred_clip(false);
    let res_def_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_ok,
        pdk: &pdk,
        drawing_bindings: &db_def_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_def_ok.passed,
        "deferred via landing onto verified composite private site clipping unselected right must \
         pass: {:?}",
        res_def_ok.entries
    );

    // With `all_of(["left", "right"])`, `v` still qualifies cleanly on `left ∪ b`
    // (zero `via_landing` violations), yet `v`'s cut overlapping `right` inside
    // `b` MUST NOT falsely attach to `X1.vdd:right` or bridge `right` into `C0`.
    let res_def_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_ok,
        pdk: &pdk,
        drawing_bindings: &db_def_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(!res_def_all.passed);
    assert!(
        res_def_all
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
        "valid composite via landing must not report via_landing: {:?}",
        res_def_all.entries
    );
    assert_eq!(
        res_def_all.derived_can_leave_open.get("vdd"),
        Some(&false),
        "deferred via on left ∪ b must not falsely bridge unselected X1.vdd:right"
    );
    assert!(
        res_def_all.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:vdd:")
                && e.site_key == "right"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "X1.vdd:right must stay uncovered when only incidentally overlapped inside b: {:?}",
        res_def_all.entries
    );

    // (e) If the `PrivateSite` ITSELF is an invalid disconnected union
    //     (`left ∪ b ∪ right`), the deferred via MUST STILL BE REJECTED with
    //     `via_landing` alongside the private site's `export_union`.
    let (tree_def_bad_ps, db_def_bad_ps) = build_deferred_clip(true);
    let res_def_bad_ps = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_bad_ps,
        pdk: &pdk,
        drawing_bindings: &db_def_bad_ps,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_def_bad_ps.passed);
    assert!(
        res_def_bad_ps
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v"),
        "deferred via must not qualify on an invalid disconnected PrivateSite: {:?}",
        res_def_bad_ps.entries
    );
    assert!(
        res_def_bad_ps
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union"),
        "invalid PrivateSite must still report export_union: {:?}",
        res_def_bad_ps.entries
    );

    // (f) Pass-1 same-layer wire+site composite via landing on `left ∪ b`
    //     where `b` is same-layer joined to `left` and clips `right`: `v`
    //     passes cleanly without `via_landing`, and never falsely bridges `right`.
    let mut pb_ws = ParentBuilder::default();
    let wb_ws = pb_ws.add_wire("m1", "vdd", (-250, 110, 190, 500));
    pb_ws.db.run_contributions[wb_ws as usize].run_id = "b".to_string();
    let feed_ws = pb_ws.add_wire("m2", "vdd", (-320, 110, 140, 250));
    pb_ws.db.run_contributions[feed_ws as usize].run_id = "feed".to_string();
    pb_ws.add_via_pad("v", "m1", "vdd", (-300, 110, 120, 250));
    pb_ws.add_via_cut("v", "via1", "vdd", (-30, 130, 70, 230));
    pb_ws.add_via_pad("v", "m2", "vdd", (-300, 110, 120, 250));
    let (tree_ws, db_ws) = pb_ws.finish();
    let parent_ws_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-320, 110, 140, 250)], false, vec![])],
        )],
        vec![],
    );
    let res_ws_any = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_ws_m2,
        tree: &tree_ws,
        pdk: &pdk,
        drawing_bindings: &db_ws,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_ws_any.passed,
        "wire+site composite via landing on left ∪ b clipping right must pass: {:?}",
        res_ws_any.entries
    );
    let res_ws_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_ws_m2,
        tree: &tree_ws,
        pdk: &pdk,
        drawing_bindings: &db_ws,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(!res_ws_all.passed);
    assert!(
        res_ws_all
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:"))
    );
    assert_eq!(res_ws_all.derived_can_leave_open.get("vdd"), Some(&false));

    // (g) Public exported `union(left, run(b))` consistency: even when unbound
    //     `forwarded_copies` include both `left` and `right`, single-component
    //     coverage passes cleanly; adding an empty gap reports `export_gap`
    //     rather than falsely blaming clipped `right`.
    let push_both_fwds = |db: &mut DrawingBindings| {
        for (key, r) in [("left", (-600, 0, 0, 300)), ("right", (0, 0, 600, 300))] {
            db.forwarded_copies.push(ForwardedCopy {
                scope: "inner".to_string(),
                instance: "X1".to_string(),
                child_port: "vdd".to_string(),
                child_site_key: key.to_string(),
                parent_port: "vdd".to_string(),
                parent_site_key: String::new(),
                layer: "m1".to_string(),
                rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
                region: MessageField::some(reg(&[r]).to_proto()),
                ..Default::default()
            });
        }
    };
    let pub_union_ok = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(-600, 0, 0, 300), (-400, 170, 190, 500)],
                false,
                vec![("X1", "vdd", "left")],
            )],
        )],
        vec![],
    );
    let (tree_pub, mut db_pub) = build_joined_clip();
    push_both_fwds(&mut db_pub);
    let res_pub_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &pub_union_ok,
        tree: &tree_pub,
        pdk: &pdk,
        drawing_bindings: &db_pub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_pub_ok.passed,
        "public union(left, run(b)) with incidental forwarded overlap on right must pass: {:?}",
        res_pub_ok.entries
    );

    let pub_union_gap = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(-800, 0, 0, 300), (-400, 170, 190, 500)],
                false,
                vec![("X1", "vdd", "left")],
            )],
        )],
        vec![],
    );
    let res_pub_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &pub_union_gap,
        tree: &tree_pub,
        pdk: &pdk,
        drawing_bindings: &db_pub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_pub_gap.passed);
    assert!(
        res_pub_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "public union(left, run(b), gap) with incidental clip on right must report export_gap: \
         {:?}",
        res_pub_gap.entries
    );
}
