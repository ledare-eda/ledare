// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What G13's passes read of the cell, its statements and its schematic
//! before the first of them draws (`Given`): the cell's own shapes and
//! least-width lines, its boxes, the nets that its symmetry and its matched
//! groups pair, and what the passes' rooms share (`Shared`).

use std::collections::{HashMap, HashSet};

use draw_inputs::Failure;
use draw_rows::Object;
use geometry::{Rect, Side};
use relaxed_room::Kept;
use statements::{Relaxation, Relaxed, Stated};

use super::{Images, Shared, drawn_of, matched_nets_of};
use crate::cells::Flat;
use crate::{Finishing, Stop, devices, intents};

/// What the passes read before the first of them draws.
pub(super) struct Given {
    /// Each net's mirror image, by which the widths pair lines, and those by
    /// which the pads and the end caps pair (`finishing_images`).
    pub(super) images: Images,
    pub(super) pad_images: Images,
    /// The nets that one matched member alone uses, and each matched group's
    /// of them, by member (`private_nets`).
    pub(super) matched_nets: HashSet<String>,
    pub(super) matched_groups: Vec<Vec<HashSet<String>>>,
    pub(super) stated: Exceptions,
    /// The routing's vias' cuts that statements name, each with its via.
    pub(super) cut_vias: HashMap<(String, Rect), String>,
    /// The cell's own shapes, in their order.
    pub(super) own: Vec<Flat>,
    /// Those of them that are lines of their metal's least width.
    pub(super) lines: Vec<Flat>,
    /// The cell's box, and that box with the pads that its routing reserves.
    pub(super) bbox: Rect,
    pub(super) reserved_box: Rect,
    /// What the passes' rooms share.
    pub(super) shared: Shared,
}

/// The statements that keep a pass's metal out, by their kinds; those that
/// allow the least space are the rooms' (`Shared::spaces`).
pub(super) struct Exceptions {
    pub(super) no_widening: Vec<Relaxation>,
    pub(super) no_end_pads: Vec<Relaxation>,
    pub(super) no_notch_fill: Vec<Relaxation>,
    pub(super) least_enclosures: Vec<Relaxation>,
    pub(super) least_end_caps: Vec<Relaxation>,
}

/// The separation in nm that spacing statements ask of two nets on a metal,
/// by the nets, in their order, and the metal, in the order first stated.
type Separations = Vec<((String, String, String), i128)>;

impl Finishing<'_, '_> {
    /// What the passes read before the first of them draws.
    pub(super) fn given(&self) -> Result<Given, Stop> {
        let tech = &self.inputs.tech;
        let (images, pad_images) = self.finishing_images()?;
        let (matched_nets, matched_groups) = self.private_nets();
        // The shapes that may reach each side (finishing_techniques.rs's `edge_shapes`).
        let allowed: Vec<(Side, Vec<Kept>)> = self
            .edge_shapes()?
            .into_iter()
            .map(|(side, shapes)| {
                (
                    side,
                    shapes
                        .into_iter()
                        .map(|(layer, rect, net)| Kept {
                            layer,
                            rect,
                            net,
                            relaxed_strip: false,
                        })
                        .collect(),
                )
            })
            .collect();
        let separations = self.separations()?;
        let keep_off = self.kept_off_gates()?;
        let cut_vias = self.named_vias()?;
        let own = self.own_shapes();
        let viewed: Vec<joined::Shape> = own.iter().map(|s| drawn_of(s).shape).collect();
        let lines: Vec<Flat> = relaxed_widths::least_width_lines(tech, &viewed)
            .map_err(|f| self.room_failed(f))?
            .into_iter()
            .map(|i| own[i].clone())
            .collect();
        let bbox = self.bbox()?;
        let reserved_box = Rect::bounding(
            std::iter::once(bbox).chain(self.drawing.own.reserved_pads.iter().copied()),
        )
        .unwrap_or(bbox);
        let pins: Vec<Kept> = self
            .drawing
            .cell
            .pins
            .iter()
            .map(|p| Kept {
                layer: p.layer.clone(),
                rect: cell_tree::rect(p.rect.as_option()),
                net: p.net.clone(),
                relaxed_strip: false,
            })
            .collect();
        let checked_abutment = self.checked_eligible_abutment()?;
        let checked_sites = self.nonrectangular_sites()?;
        Ok(Given {
            images,
            pad_images,
            matched_nets,
            matched_groups,
            stated: Exceptions {
                no_widening: self.relaxations(Relaxed::NoWidening),
                no_end_pads: self.relaxations(Relaxed::NoEndPads),
                no_notch_fill: self.relaxations(Relaxed::NoNotchFill),
                least_enclosures: self.relaxations(Relaxed::LeastEnclosures),
                least_end_caps: self.relaxations(Relaxed::LeastEndCaps),
            },
            cut_vias,
            own,
            lines,
            bbox,
            reserved_box,
            shared: Shared {
                pins,
                abutting: self.abutting_sides(),
                allowed,
                checked_abutment,
                separations,
                keep_off,
                least: self.least_rows(),
                spaces: self.relaxations(Relaxed::AllowMinSpace),
                checked_sites,
            },
        })
    }

    /// A matched member's nets that no other member uses: its private
    /// ones, which the widths pair; and each group's, by member.
    fn private_nets(&self) -> (HashSet<String>, Vec<Vec<HashSet<String>>>) {
        let matched = circuit::intents::matched_members(self.module);
        let mut uses: HashMap<String, usize> = HashMap::new();
        for device in devices(self.module) {
            if matched.contains(device.name.as_str()) {
                for net in matched_nets_of(device) {
                    *uses.entry(net).or_default() += 1;
                }
            }
        }
        let private: HashSet<String> = uses
            .iter()
            .filter(|(_, n)| **n == 1)
            .map(|(net, _)| net.clone())
            .collect();
        let by_name: HashMap<&str, &circuit_rust_proto::ledare::Device> = devices(self.module)
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect();
        let groups = intents(self.module)
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(circuit_rust_proto::ledare::intent::Kind::Match(group)) => Some(
                    group
                        .members
                        .iter()
                        .filter_map(|m| by_name.get(m.as_str()))
                        .map(|d| {
                            matched_nets_of(d)
                                .into_iter()
                                .filter(|n| private.contains(n))
                                .collect()
                        })
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        (private, groups)
    }

    /// The spacing statements' separations, each exact, as Python's ints
    /// hold them, the largest of a key's and none below 0; held to 64 bits
    /// where a room reads them.
    fn separations(&self) -> Result<Separations, Stop> {
        let tech = &self.inputs.tech;
        let metals: Vec<String> = tech
            .pdk()
            .layout
            .as_option()
            .map(|l| l.metals.iter().skip(1).cloned().collect())
            .unwrap_or_default();
        let mut separations: Separations = Vec::new();
        let mut separation_at: HashMap<(String, String, String), usize> = HashMap::new();
        for s in self.stated() {
            let Stated::Spaced(spaced) = s else { continue };
            for a in &spaced.a {
                for b in &spaced.b {
                    let (x, y) = if a <= b { (a, b) } else { (b, a) };
                    for layer in &metals {
                        let space = tech.space(layer, None).map_err(|e| self.rules_failed(e))?;
                        let nm = i128::from(spaced.times) * i128::from(space);
                        let key = (x.clone(), y.clone(), layer.clone());
                        match separation_at.get(&key) {
                            Some(&at) => separations[at].1 = separations[at].1.max(nm),
                            None => {
                                separation_at.insert(key.clone(), separations.len());
                                separations.push((key, nm.max(0)));
                            }
                        }
                    }
                }
            }
        }
        Ok(separations)
    }

    /// The routing's vias' cuts that statements name.
    fn named_vias(&self) -> Result<HashMap<(String, Rect), String>, Stop> {
        let mut vias: HashMap<(String, Rect), String> = HashMap::new();
        for named in &self.drawing.own.named_cuts {
            let Object::Lowered(bytes) = named else {
                continue;
            };
            let cut = build_decode::decode::<cell_rust_proto::ledare::NamedCut>(bytes)
                .map_err(|error| Failure::Unread(format!("a named cut: {error}")))?;
            if let Some(shape) = cut.cut.as_option() {
                vias.insert(
                    (shape.layer.clone(), cell_tree::rect(shape.rect.as_option())),
                    cut.via.clone(),
                );
            }
        }
        Ok(vias)
    }

    /// The sides on which the cell abuts its neighbours, each once, in the
    /// order stated.
    fn abutting_sides(&self) -> Vec<Side> {
        let mut abutting: Vec<Side> = Vec::new();
        for edge in &self.drawing.own.abutting {
            let side = match edge.name() {
                "top" => Side::Top,
                "bottom" => Side::Bottom,
                "left" => Side::Left,
                _ => Side::Right,
            };
            if !abutting.contains(&side) {
                abutting.push(side);
            }
        }
        abutting
    }

    /// The checked child pins of the cell's rows whose regions are no
    /// rectangle.
    ///
    /// Only nonrectangular checked child pins constrain G13 finishing
    /// additions (preventing relaxed pads, notch fills, or widening strips
    /// from spilling into the pin's notches/cavities). Rectangular checked pins
    /// already enforce required via-pad containment before finishing and
    /// retain standard G13 widening and relaxed enclosures.
    fn nonrectangular_sites(&self) -> Result<Vec<relaxed_room::CheckedSite>, Stop> {
        let mut sites: Vec<relaxed_room::CheckedSite> = Vec::new();
        let view = crate::checks::RowsView::of(self)?;
        let Some(rows) = view.as_ref().and_then(|v| v.placed.rows.as_option()) else {
            return Ok(sites);
        };
        for contact in rows.rows.iter().flat_map(|row| &row.contacts) {
            if !contact.checked_site {
                continue;
            }
            let (Some(shape), Some(proto_region)) =
                (contact.shape.as_option(), contact.site_region.as_option())
            else {
                continue;
            };
            if let Ok(region) = physical_interface::Region::from_proto_normalized(proto_region)
                && !region.is_empty()
                && region.single_rect().is_none()
            {
                sites.push(relaxed_room::CheckedSite {
                    layer: shape.layer.clone(),
                    net: shape.net.clone(),
                    region,
                });
            }
        }
        Ok(sites)
    }
}
