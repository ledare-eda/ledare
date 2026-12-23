// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diagram's `left_to_right`s and `top_to_bottom`s on the canvas: of each
//! item, the whole list, which the view draws as one line with a tick at each
//! item, and its other items (`listed`), which light up. Where an item's nearest
//! limit is its neighbour in the list, or the track or column that holds the
//! neighbour, the line stands for that limit's arrow (`OrderArrow::listed`).

use std::collections::{BTreeMap, BTreeSet};

use expansion_rust_proto::ledare::stick::{OrderedItem, OrderedList};
use graph_rust_proto::ledare::routing::{node, spatial_order::Direction};

use super::SceneInput;
use super::netlist::NetlistData;
use super::routing::RoutingData;
use super::rows::SceneGeom;
use super::types::{EntityItem, ListedThing, OverlayKind, ViaGlyphItem};

/// Gives each point that an ordered list names and that has no glyph of its own
/// an entity and one: where a via lands on a cell's pin, the pin, and where a
/// column joins a track on one metal, the junction. After the constraint
/// overlays, so that hovering it shows its lists and no label.
pub(super) fn add_points(
    ctx: &SceneInput<'_>,
    netlist: &NetlistData,
    routing: &RoutingData,
    geom: &mut SceneGeom,
) {
    let items = (ctx.inputs.expanded.ordered_lists.iter()).flat_map(|list| &list.items);
    for item in items.filter(|item| item.segments.is_empty()) {
        let [name] = &item.nodes[..] else {
            continue;
        };
        if geom.entity_by_name.contains_key(name) {
            continue;
        }
        let Some(&(lx, ly)) = ctx.logical.nodes.get(name) else {
            continue;
        };
        let kind = ctx.graph.nodes.iter().find_map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) if p.name == *name => {
                let layer = ctx.prop_pins.get(p.source.as_str());
                let layer = layer.map(|s| ctx.layer_idx(&s.layer));
                Some(("pin", format!("on the pin `{}`", p.source), layer))
            }
            Some(node::Kind::Junction(j)) if j.name == *name => {
                let on = format!("a join on `{}`", j.layer);
                Some(("junction", on, Some(ctx.layer_idx(&j.layer))))
            }
            _ => None,
        });
        let Some((kind, what, layer)) = kind else {
            continue;
        };
        let known = ctx.logical.node_analysis.get(name);
        let (px, py) = ctx.prop_points.get(name).copied().unwrap_or((lx, ly));
        let net_name = routing.node_nets.get(name).cloned().unwrap_or_default();
        let net = netlist.net_index.get(&net_name).copied();
        let source = (ctx.origin_by_name.get(name.as_str()))
            .map(|o| ctx.format_origin(o))
            .unwrap_or_default();
        let entity = geom.entities.len();
        geom.entity_by_name.insert(name.clone(), entity);
        geom.entities.push(EntityItem {
            name: name.clone(),
            kind: kind.to_owned(),
            title: format!("`{}`, {what} ({net_name})", item.label),
            source,
            net,
            device: None,
            layer,
            anchored: Some(!known.is_some_and(|k| k.free_x)),
            freedom: if known.is_some_and(|k| k.free_x) {
                "free".to_owned()
            } else {
                "anchored".to_owned()
            },
            l_box: [lx - 5.0, ly - 5.0, lx + 5.0, ly + 5.0],
            p_box: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
            detail: format!("`{}`, {what}, on `{net_name}`.", item.label),
            held_by: known.map_or_else(
                || vec![format!("Stands {what}.")],
                |known| known.held_by.clone(),
            ),
            left_open: known.map_or_else(Vec::new, |known| known.left_open.clone()),
            prop_note: format!("Placed at ({:.3}, {:.3}) µm.", px * 1e-3, py * 1e-3),
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            listed: Vec::new(),
            mask_nbrs: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });
        geom.vias.push(ViaGlyphItem {
            entity,
            kind: "point".to_owned(),
            free_x: false,
            col_via: false,
            way: "1".to_owned(),
            no_end_pad: false,
            lx,
            ly,
            px,
            py,
            net,
        });
    }
}

/// Attaches each ordered list to the entities of its items: a via's or a pin's
/// own, a column's, and a wire's track's, as no wire is hovered itself. Contacts
/// have no entity, so that their list is their column's.
pub(super) fn attach(ctx: &SceneInput<'_>, geom: &mut SceneGeom) {
    let placed = contacts_as_placed(ctx);
    for list in &ctx.inputs.expanded.ordered_lists {
        let across = list.direction.as_known() == Some(Direction::LEFT_TO_RIGHT);
        let things: Vec<ListedThing> = (list.items.iter())
            .map(|item| ListedThing {
                contacts: !item.contacts.is_empty(),
                places: places(ctx, &placed, item),
            })
            .collect();
        // Of each item its entity, and that of what it stands on along the
        // list's direction, a track or a column.
        let on: Vec<[Option<usize>; 2]> = (list.items.iter())
            .map(|item| match &item.nodes[..] {
                [one] if item.segments.is_empty() => [
                    geom.entity_by_name.get(one).copied(),
                    line_of(ctx, geom, one, across),
                ],
                _ => {
                    let track_or_column = |s: &String| line_with(ctx, geom, s);
                    [item.segments.iter().find_map(track_or_column), None]
                }
            })
            .collect();
        let mut hovered: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (at, [own, _]) in on.iter().enumerate() {
            if let Some(own) = own {
                hovered.entry(*own).or_default().push(at);
            }
        }
        for (&ei, at) in &hovered {
            let beside: BTreeSet<usize> = (at.iter())
                .flat_map(|&k| [k.checked_sub(1), Some(k + 1)])
                .filter_map(|k| on.get(k?))
                .flatten()
                .flatten()
                .copied()
                .collect();
            let entity = &mut geom.entities[ei];
            let mut pointed: BTreeSet<usize> = BTreeSet::new();
            for overlay in &mut entity.overlays {
                if let OverlayKind::OrderArrow {
                    l,
                    peer: Some(peer),
                    listed,
                    ..
                } = overlay
                {
                    *listed |= beside.contains(peer) && (l[1] == l[3]) == across;
                    if !*listed {
                        pointed.insert(*peer);
                    }
                }
            }
            let (kept, lined): (Vec<usize>, Vec<usize>) =
                (entity.nbrs.iter()).partition(|n| !beside.contains(n) || pointed.contains(n));
            entity.nbrs = kept;
            entity.mask_nbrs.extend(lined);
            for &other in hovered.keys() {
                if other != ei && !entity.listed.contains(&other) {
                    entity.listed.push(other);
                }
            }
            for &at in at {
                entity.held_by.push(sentence(ctx, list, across, at));
            }
            entity.overlays.push(OverlayKind::List {
                things: things.clone(),
                at: at.clone(),
                across,
            });
        }
    }
}

/// What the inspector says of item `at` of `list`: its place in the list's text,
/// where it is picked out.
fn sentence(ctx: &SceneInput<'_>, list: &OrderedList, across: bool, at: usize) -> String {
    let word = if across {
        "left_to_right"
    } else {
        "top_to_bottom"
    };
    let mut said: Vec<String> = (list.items.iter().enumerate())
        .map(|(k, item)| {
            if k == at {
                format!("**{}**", item.label)
            } else {
                item.label.clone()
            }
        })
        .collect();
    if !list.layers.is_empty() {
        let layers: Vec<String> = list.layers.iter().map(|l| format!("\"{l}\"")).collect();
        said.push(format!("layers = [{}]", layers.join(", ")));
    }
    let loc = ctx.format_loc(list.start);
    let loc = if loc.is_empty() {
        loc
    } else {
        format!(" ({loc})")
    };
    format!(
        "{} of {} in `{word}({})`{loc}.",
        at + 1,
        list.items.len(),
        said.join(", ")
    )
}

/// Each contact of the rows as the lowering leaves them, by name.
fn contacts_as_placed<'a>(ctx: &SceneInput<'a>) -> BTreeMap<&'a str, [f64; 4]> {
    let contacts = ctx.rows_prop.rows.iter().flat_map(|r| &r.contacts);
    contacts
        .filter_map(|c| {
            let r = c.shape.as_option()?.rect.as_option()?;
            let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
            Some((c.name.as_str(), rect))
        })
        .collect()
}

/// Where `item` stands, in Logical and in Proportional: around its nodes, or
/// each of its contacts.
fn places(
    ctx: &SceneInput<'_>,
    placed: &BTreeMap<&str, [f64; 4]>,
    item: &OrderedItem,
) -> Vec<([f64; 4], [f64; 4])> {
    if !item.contacts.is_empty() {
        let of = |c: &String| {
            let l = *ctx.logical.contacts.get(c)?;
            Some((l, placed.get(c.as_str()).copied().unwrap_or(l)))
        };
        return item.contacts.iter().filter_map(of).collect();
    }
    let around = |at: &dyn Fn(&String) -> Option<(f64, f64)>| -> Option<[f64; 4]> {
        let start: Option<[f64; 4]> = None;
        (item.nodes.iter().filter_map(at)).fold(start, |b, (x, y)| {
            let [x0, y0, x1, y1] = b.unwrap_or([x, y, x, y]);
            Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)])
        })
    };
    let l = around(&|n| ctx.logical.nodes.get(n).copied());
    let p = around(&|n| {
        let placed = ctx.prop_points.get(n).copied();
        placed.or_else(|| ctx.logical.nodes.get(n).copied())
    });
    l.zip(p).into_iter().collect()
}

/// The entity of the track, or for a list `across` the column, that `node`
/// stands on.
fn line_of(ctx: &SceneInput<'_>, geom: &SceneGeom, node: &str, across: bool) -> Option<usize> {
    let logical = &ctx.logical;
    let line = if across {
        let on = |nodes: &[String]| nodes.iter().any(|n| n == node);
        (logical.columns.iter()).find_map(|(name, c)| on(&c.nodes).then_some(name))
    } else {
        (logical.node_analysis.get(node)).and_then(|known| known.track.as_ref())
    };
    geom.entity_by_name.get(line?).copied()
}

/// The entity of the track or column whose piece `segment` is.
fn line_with(ctx: &SceneInput<'_>, geom: &SceneGeom, segment: &str) -> Option<usize> {
    let holds = |segments: &[String]| segments.iter().any(|s| s == segment);
    let logical = &ctx.logical;
    let line = (logical.columns.iter())
        .find_map(|(name, c)| holds(&c.segments).then_some(name))
        .or_else(|| {
            (logical.tracks.iter()).find_map(|(name, t)| holds(&t.segments).then_some(name))
        })?;
    geom.entity_by_name.get(line).copied()
}
