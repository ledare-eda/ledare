// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The native rows, a shape and an object from their messages
//! (rows/placed.proto, cell.proto), as rows_messages.py's
//! `rows_of_message`, `shape_of_message` and `object_of_message` decode
//! them, with their refusals in its words and order: a gap, an alignment, a
//! contact's kind, an object's role or a shape's source of no value; an
//! empty rectangle, a record's channel among them; a shape's index outside
//! `shapes`; and a name, or a shape, that a mapping holds twice. It reads no
//! field against another: what the lowering reads so, the crate's `rows_of`
//! checks.

use std::collections::BTreeSet;

use buffa::EnumValue;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::port;
use geometry::Rect;
use ledare_literals::quoted;
use lowered_rows::{
    Bridge, Contact, ContinuableOffer, EndSide, Frame, Kind, Object, Role, Row, Rows,
};
use physical_interface_rust_proto::ledare::Axis;
use placed::{
    Align, Apart, Gap, MatchedGroup, MatchedMember, PlacedChannels, Reach, StepReach, Stepped,
};
use placed_rust_proto::ledare::rows as view;
use shapes::Shape;

use crate::{shape_repr, unique};

/// The rows that `message` holds, or the words of the ValueError that
/// rows_messages.py's `rows_of_message` refuses it with.
pub fn rows_of_message(message: &view::Rows) -> Result<Rows, String> {
    let shapes = message
        .shapes
        .iter()
        .enumerate()
        .map(|(i, s)| shape_of_message(s, &format!("shapes[{i}]")))
        .collect::<Result<Vec<Shape>, String>>()?;
    // The message's own reference: `owners` and `edges` key a shape by its
    // index in `shapes`, which must name one of them.
    let shape = |field: &str, index: i32| -> Result<Shape, String> {
        usize::try_from(index)
            .ok()
            .and_then(|i| shapes.get(i))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "{field}: shape {index} of {} shapes is none of them",
                    shapes.len()
                )
            })
    };
    let rows = message
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| row_of(r, &format!("rows[{i}]")))
        .collect::<Result<Vec<Row>, String>>()?;
    let mut frames = Vec::new();
    for (i, f) in message.frames.iter().enumerate() {
        let envelope = rect_of(&f.envelope, &format!("frames[{i}].envelope"))?;
        let extent = rect_of(&f.extent, &format!("frames[{i}].extent"))?;
        let shapes = f
            .shapes
            .iter()
            .enumerate()
            .map(|(j, s)| shape_of_message(s, &format!("frames[{i}].shapes[{j}]")))
            .collect::<Result<Vec<Shape>, String>>()?;
        let fill_markers = (f.fill_markers.iter().enumerate())
            .map(|(j, m)| {
                let rect = rect_of(&m.rect, &format!("frames[{i}].fill_markers[{j}].rect"))?;
                Ok((m.layer.clone(), rect, m.group))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let bridges = (f.bridges.iter().enumerate())
            .map(|(j, b)| {
                let rect = rect_of(&b.rect, &format!("frames[{i}].bridges[{j}].rect"))?;
                Ok(Bridge {
                    layer: b.layer.clone(),
                    rect,
                    group: b.group,
                    row: b.row.clone(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        frames.push(Frame {
            name: f.name.clone(),
            rows: f.rows.clone(),
            offset: f.offset,
            envelope,
            extent,
            shapes,
            cells: f.cells.clone(),
            fill_markers,
            bridges,
            device_class: f.device_class.clone(),
        });
    }
    let pins = unique(
        "pins",
        message.pins.iter().enumerate().map(|(i, p)| {
            Ok((
                p.name.clone(),
                shape_of_message(&p.shape, &format!("pins[{i}].shape"))?,
            ))
        }),
        |k| quoted(k),
    )?;
    let objects = unique(
        "objects",
        message.objects.iter().enumerate().map(|(i, o)| {
            Ok((
                o.name.clone(),
                object_of_message(o, &format!("objects[{i}]"))?,
            ))
        }),
        |k| quoted(k),
    )?;
    let anchors = unique(
        "anchors",
        message
            .anchors
            .iter()
            .map(|a| Ok((a.name.clone(), a.row.clone()))),
        |k| quoted(k),
    )?;
    let owners = unique(
        "owners",
        message
            .owners
            .iter()
            .map(|o| Ok((shape("owners", o.shape)?, o.row.clone()))),
        shape_repr,
    )?;
    let edges = unique(
        "edges",
        message.edges.iter().map(|e| {
            Ok((
                shape("edges", e.shape)?,
                (
                    (e.bottom.row.clone(), e.bottom.above),
                    (e.top.row.clone(), e.top.above),
                ),
            ))
        }),
        shape_repr,
    )?;
    let viewed = unique(
        "viewed",
        message
            .viewed
            .iter()
            .map(|v| Ok((shape("viewed", v.shape)?, v.rows.clone()))),
        shape_repr,
    )?;
    let reaches = message.reaches.iter().map(reach_of).collect();
    let stepped = message
        .stepped
        .iter()
        .map(|s| Stepped {
            row: s.row.clone(),
            steps: s
                .steps
                .iter()
                .map(|step| StepReach {
                    limit: step.limit,
                    reach: reach_of(&step.reach),
                    apart: step
                        .apart
                        .iter()
                        .map(|a| Apart {
                            lower: a.lower.clone(),
                            upper: a.upper.clone(),
                            least: a.least,
                            reason: a.reason.clone(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    let stated = message
        .stated
        .iter()
        .map(gap_of)
        .collect::<Result<Vec<Gap>, String>>()?;
    let frame_gaps = message
        .frame_gaps
        .iter()
        .map(gap_of)
        .collect::<Result<Vec<Gap>, String>>()?;
    let align = match message.align.as_option() {
        Some(align) => Some(align_of(align)?),
        None => None,
    };
    let rects = |found: &[RectMessage], field: &str| -> Result<Vec<Rect>, String> {
        found
            .iter()
            .enumerate()
            .map(|(k, r)| rect_of(r, &format!("{field}[{k}]")))
            .collect()
    };
    let mut matched_groups = Vec::with_capacity(message.matched_groups.len());
    for (i, g) in message.matched_groups.iter().enumerate() {
        let mut held = Vec::with_capacity(g.held.len());
        for (j, m) in g.held.iter().enumerate() {
            held.push(MatchedMember {
                member: m.member.clone(),
                nets: m.nets.clone(),
                instance: m.instance.clone(),
                row: m.row.clone(),
                channels: rects(
                    &m.channels,
                    &format!("matched_groups[{i}].held[{j}].channels"),
                )?,
            });
        }
        matched_groups.push(MatchedGroup {
            group: g.group.clone(),
            members: g.members.clone(),
            no_unrelated_conductors: g.no_unrelated_conductors,
            equal_metal_coverage: g.equal_metal_coverage,
            held,
        });
    }
    let placed_channels = message
        .placed_channels
        .iter()
        .enumerate()
        .map(|(i, c)| {
            Ok(PlacedChannels {
                instance: c.instance.clone(),
                row: c.row.clone(),
                channels: rects(&c.channels, &format!("placed_channels[{i}].channels"))?,
            })
        })
        .collect::<Result<Vec<PlacedChannels>, String>>()?;
    let fingers = message
        .fingers
        .iter()
        .enumerate()
        .map(|(i, f)| {
            Ok((
                rect_of(&f.rect, &format!("fingers[{i}]"))?,
                f.device.clone(),
            ))
        })
        .collect::<Result<Vec<(Rect, String)>, String>>()?;
    Ok(Rows {
        rows,
        frames,
        pins,
        objects,
        anchors,
        owners,
        edges,
        reaches,
        stepped,
        least: message.least.clone(),
        beyond: message
            .beyond
            .iter()
            .map(|a| Apart {
                lower: a.lower.clone(),
                upper: a.upper.clone(),
                least: a.least,
                reason: a.reason.clone(),
            })
            .collect(),
        marker_bounds: message
            .marker_bounds
            .iter()
            .map(|a| Apart {
                lower: a.lower.clone(),
                upper: a.upper.clone(),
                least: a.least,
                reason: a.reason.clone(),
            })
            .collect(),
        viewed,
        stated,
        frame_gaps,
        align,
        shapes,
        matched_groups,
        placed_channels,
        fingers,
    })
}

/// The shape that `m` holds (`shape_of_message`): refused, naming `field`,
/// where its source is a value that cell.proto doesn't know or its
/// rectangle is empty.
pub fn shape_of_message(m: &ShapeMessage, field: &str) -> Result<Shape, String> {
    // A source that cell.proto doesn't know comes off the wire unknown.
    if let EnumValue::Unknown(source) = m.source {
        return Err(format!("{field}.source: unknown value {source}"));
    }
    Ok(Shape {
        layer: m.layer.clone(),
        rect: rect_of(&m.rect, &format!("{field}.rect"))?,
        net: m.net.clone(),
        source: m.source.to_i32(),
        relaxed_strip: m.relaxed_strip,
    })
}

/// The object that `m` holds (`object_of_message`): refused where its role
/// is none of an object's, its rectangle, `field`'s, is empty, a space's
/// layer comes twice, or it stands for no layer but lists layers or spaces.
/// Its cells (`Object.cells`), which the layout view draws, the lowering
/// doesn't read.
pub fn object_of_message(m: &view::Object, field: &str) -> Result<Object, String> {
    use view::object::Role as R;
    let role = match m.role {
        EnumValue::Known(R::NONE) => None,
        EnumValue::Known(R::BOUND) => Some(Role::Bound),
        EnumValue::Known(R::RAIL) => Some(Role::Rail),
        EnumValue::Known(R::METAL) => Some(Role::Metal),
        EnumValue::Known(R::SUPPORT) => Some(Role::Support),
        EnumValue::Unknown(number) => {
            return Err(format!(
                "object {}: role {number} is none of an object's",
                quoted(&m.name)
            ));
        }
    };
    if m.no_layers && (!m.layers.is_empty() || !m.spaces.is_empty()) {
        return Err(format!(
            "object {}: it stands for no layer, so it lists no layers and no spaces of its own",
            quoted(&m.name)
        ));
    }
    let rect = rect_of(&m.rect, &format!("{field}.rect"))?;
    let spaces = unique(
        &format!("object {}'s spaces", quoted(&m.name)),
        m.spaces.iter().map(|s| Ok((s.layer.clone(), s.nm))),
        |k| quoted(k),
    )?;
    let net_spaces = unique(
        &format!("object {}'s spaces from its own net", quoted(&m.name)),
        m.net_spaces.iter().map(|s| Ok((s.layer.clone(), s.nm))),
        |k| quoted(k),
    )?;
    Ok(Object {
        rect,
        layers: m.layers.clone(),
        spaces,
        row: m.row.clone(),
        role,
        net: m.net.clone(),
        no_layers: m.no_layers,
        crosses: m
            .crosses
            .iter()
            .map(|c| (c.layer.clone(), c.other.clone(), c.nm))
            .collect(),
        net_spaces,
    })
}

/// The rectangle that `m` holds, an unset one's every coordinate 0: an
/// empty one refused, naming `field` (`_rect_of`).
pub fn rect_of(m: &RectMessage, field: &str) -> Result<Rect, String> {
    Rect::checked(m.x0, m.y0, m.x1, m.y1).map_err(|empty| format!("{field}: {empty}"))
}

fn row_of(m: &view::Row, field: &str) -> Result<Row, String> {
    let envelope = rect_of(&m.envelope, &format!("{field}.envelope"))?;
    let rail = match m.rail.as_option() {
        Some(rail) => Some(contact_of(rail, &format!("{field}.rail"))?),
        None => None,
    };
    // A tap row's rail lies across its row, whatever a contact may say.
    if let Some(rail) = rail.as_ref().filter(|r| r.upright) {
        return Err(format!(
            "contact {}: a tap row's rail lies across its row, so it doesn't stand upright",
            quoted(&rail.name)
        ));
    }
    let contacts = m
        .contacts
        .iter()
        .enumerate()
        .map(|(i, c)| contact_of(c, &format!("{field}.contacts[{i}]")))
        .collect::<Result<Vec<Contact>, String>>()?;
    Ok(Row {
        name: m.name.clone(),
        offset: m.offset,
        envelope,
        frame: m.frame.clone(),
        rail,
        contacts,
        clearance: m.clearance,
        markers: m.markers.clone(),
    })
}

fn contact_of(m: &view::Contact, field: &str) -> Result<Contact, String> {
    use view::contact::Kind as K;
    let kind = match m.kind {
        EnumValue::Known(K::GATE) => Kind::Gate,
        EnumValue::Known(K::SD) => Kind::Sd,
        EnumValue::Known(K::RAIL) => Kind::Rail,
        EnumValue::Known(K::TERMINAL) => Kind::Terminal,
        _ => {
            return Err(format!(
                "contact {}: kind {} is none of a contact's",
                quoted(&m.name),
                m.kind.to_i32()
            ));
        }
    };
    if m.upright && kind != Kind::Rail {
        return Err(format!(
            "contact {}: it stands upright, but is no rail",
            quoted(&m.name)
        ));
    }
    let shape = shape_of_message(&m.shape, &format!("{field}.shape"))?;
    let region = rect_of(&m.region, &format!("{field}.region"))?;
    let continuable = if m.checked_site {
        let offered_ends: Vec<_> = m
            .site_mating_ends
            .iter()
            .filter(|e| e.continuable)
            .collect();
        if offered_ends.is_empty() {
            None
        } else {
            let strip_msg = m.site_designated_rect.as_option().ok_or_else(|| {
                format!(
                    "contact {}: offers continuation ends without a designated conductor strip",
                    quoted(&m.name)
                )
            })?;
            let strip = rect_of(strip_msg, &format!("{field}.site_designated_rect"))?;
            let upright = match m.site_designated_orientation.as_known() {
                Some(Axis::AXIS_HORIZONTAL) => false,
                Some(Axis::AXIS_VERTICAL) => true,
                _ => {
                    return Err(format!(
                        "contact {}: offers continuation ends without a designated conductor \
                         orientation",
                        quoted(&m.name)
                    ));
                }
            };
            let mut ends = BTreeSet::new();
            for end in offered_ends {
                let side = match end.side.as_known() {
                    Some(port::Edge::LEFT) => EndSide::Left,
                    Some(port::Edge::RIGHT) => EndSide::Right,
                    Some(port::Edge::TOP) => EndSide::Top,
                    Some(port::Edge::BOTTOM) => EndSide::Bottom,
                    _ => {
                        return Err(format!(
                            "contact {}: continuation end has an invalid edge side",
                            quoted(&m.name)
                        ));
                    }
                };
                let axis_ok = if upright {
                    matches!(side, EndSide::Top | EndSide::Bottom)
                } else {
                    matches!(side, EndSide::Left | EndSide::Right)
                };
                if !axis_ok {
                    return Err(format!(
                        "contact {}: continuation end {} disagrees with strip orientation",
                        quoted(&m.name),
                        side.name()
                    ));
                }
                ends.insert(side);
            }
            Some(ContinuableOffer {
                strip,
                upright,
                ends,
                device: m.device.clone(),
                terminal: m.terminal.clone(),
                site_key: m.site_key.clone(),
            })
        }
    } else {
        None
    };
    let checked_site = if m.checked_site || m.site_region.as_option().is_some() {
        let proto = m.site_region.as_option().ok_or_else(|| {
            format!("{field}.site_region: checked site is missing canonical site_region")
        })?;
        let site_region = physical_interface::Region::from_proto_normalized(proto)
            .map_err(|e| format!("{field}.site_region: {e}"))?;
        if site_region.is_empty() {
            return Err(format!("{field}.site_region: site region is empty"));
        }
        Some(lowered_rows::SiteInfo {
            instance: m.device.clone(),
            port: m.terminal.clone(),
            site_key: m.site_key.clone(),
            region: site_region,
        })
    } else {
        None
    };
    Ok(Contact {
        name: m.name.clone(),
        shape,
        region,
        kind,
        up: m.up,
        matched: m.matched,
        upright: m.upright,
        no_cuts: m
            .no_cuts
            .iter()
            .map(|n| (n.cut.clone(), n.why.clone()))
            .collect(),
        checked_site,
        continuable,
    })
}

fn reach_of(m: &view::Reach) -> Reach {
    Reach {
        lower: m.lower.clone(),
        upper: m.upper.clone(),
        most: m.most,
        reason: m.reason.clone(),
    }
}

/// A gap, the rows' and a drawing's choices' (`gap_of_message`, the crate's
/// `choices_of`): refused where it is neither, or at least a length below
/// 0, in the words of `placed`'s `Gap::at_least`, which rows/placed.py's
/// `AtLeast` raises too.
pub(crate) fn gap_of(m: &view::Gap) -> Result<Gap, String> {
    use view::gap::Gap as G;
    match &m.gap {
        Some(G::Nm(nm)) => Ok(Gap::Pinned(*nm)),
        Some(G::AtLeast(nm)) => Gap::at_least(*nm),
        None => Err("a gap is neither nm nor at_least".to_string()),
    }
}

/// The alignment (`_align_of`): refused where it is set to none of its
/// forms, to a side that is neither top nor bottom, or to a link with a
/// negative frame index.
fn align_of(m: &view::Align) -> Result<Align, String> {
    use view::align::{Align as A, Side};
    match &m.align {
        Some(A::Rows(named)) => Ok(Align::Named(named.rows.clone())),
        Some(A::Links(links)) => {
            let mut out = Vec::with_capacity(links.links.len());
            for (k, link) in links.links.iter().enumerate() {
                let frame = usize::try_from(link.frame)
                    .map_err(|_| format!("align.links[{k}]: frame {} is negative", link.frame))?;
                let reference = usize::try_from(link.reference).map_err(|_| {
                    format!("align.links[{k}]: reference {} is negative", link.reference)
                })?;
                out.push(placed::AlignLink {
                    frame,
                    reference,
                    row: link.row.clone(),
                    ref_row: link.ref_row.clone(),
                });
            }
            Ok(Align::Links(out))
        }
        None => Err("align is set, but is neither a side nor rows".to_string()),
        Some(A::Side(EnumValue::Known(Side::TOP))) => Ok(Align::Top),
        Some(A::Side(EnumValue::Known(Side::BOTTOM))) => Ok(Align::Bottom),
        Some(A::Side(side)) => Err(format!(
            "align: side {} is neither top nor bottom",
            side.to_i32()
        )),
    }
}
