// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 3: vertical column discovery from `Expanded.frames` or pure-IR
//! vertical runs (for procedural `.stk.star` layouts).

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{node, segment};
use placed_rust_proto::ledare::rows::contact;

use super::constraints::{Equivalences, XConstraints};
use super::{PlaceInput, RawCol, pin_contact_kind, pin_row};

pub(super) struct ColumnsData {
    pub(super) raw_cols: Vec<RawCol>,
    pub(super) col_of_place: BTreeMap<String, usize>,
    pub(super) exported_cols: BTreeSet<String>,
    pub(super) exported_h_places: BTreeMap<String, String>,
}

pub(super) fn discover(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &XConstraints,
) -> ColumnsData {
    let PlaceInput {
        expanded,
        graph,
        multi_frame,
        frame_order,
        contacts_i,
        node_by_name,
        seg_by_name,
        seg_export_net,
        has_index,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let has_index = *has_index;
    let Equivalences {
        across,
        upright,
        node_net,
    } = eq;
    let XConstraints {
        centre_nm,
        net_partner,
        corr_names,
        at_nm,
        ..
    } = xcon;
    let centre_nm = *centre_nm;
    // 3. Columns (from `Expanded.frames` OR pure-IR vertical run discovery!).
    let mut raw_cols: Vec<RawCol> = Vec::new();
    let mut seg_to_col: BTreeMap<String, String> = BTreeMap::new();
    if has_index {
        for (fidx, fr) in expanded.frames.iter().enumerate() {
            let fname = if multi_frame {
                frame_order
                    .get(fidx)
                    .map(|(k, _, _)| k.clone())
                    .unwrap_or_else(|| fr.name.clone())
            } else {
                String::new()
            };
            for c in &fr.columns {
                let Some(first) = c.nodes.first() else {
                    continue;
                };
                raw_cols.push(RawCol {
                    label: c.label.clone(),
                    ir_name: c.label.clone(),
                    frame: fname.clone(),
                    net: c.net.clone(),
                    layer: c.layer.clone(),
                    place: across.find_ro(first),
                    nodes: c.nodes.clone(),
                    segs: Vec::new(),
                });
            }
        }
        let place_to_idx: BTreeMap<String, usize> = raw_cols
            .iter()
            .enumerate()
            .map(|(i, c)| (c.place.clone(), i))
            .collect();
        for seg in &graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(segment::Direction::UP | segment::Direction::DOWN)
            ) {
                let pu = across.find_ro(&seg.start);
                if pu == across.find_ro(&seg.end)
                    && upright.find_ro(&seg.start) != upright.find_ro(&seg.end)
                    && let Some(&ci) = place_to_idx.get(&pu)
                {
                    seg_to_col.insert(seg.name.clone(), raw_cols[ci].label.clone());
                    raw_cols[ci].segs.push(seg.name.clone());
                }
            }
        }
    } else {
        // Pure-IR vertical column discovery for `.stk.star` procedural layouts.
        let v_segs: Vec<&graph_rust_proto::ledare::routing::Segment> = graph
            .segments
            .iter()
            .filter(|s| {
                matches!(
                    s.direction.as_known(),
                    Some(segment::Direction::UP | segment::Direction::DOWN)
                )
            })
            .collect();
        let mut v_adj: BTreeMap<&str, Vec<&graph_rust_proto::ledare::routing::Segment>> =
            BTreeMap::new();
        for &s in &v_segs {
            v_adj.entry(s.start.as_str()).or_default().push(s);
            v_adj.entry(s.end.as_str()).or_default().push(s);
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut prelim: Vec<(String, RawCol)> = Vec::new();
        for &s in &v_segs {
            if seen.contains(s.name.as_str()) {
                continue;
            }
            let mut comp_s = Vec::new();
            let mut comp_n: BTreeSet<String> = BTreeSet::new();
            let mut stack = vec![s];
            while let Some(cur) = stack.pop() {
                if !seen.insert(cur.name.as_str()) {
                    continue;
                }
                comp_s.push(cur);
                for end in [cur.start.as_str(), cur.end.as_str()] {
                    if comp_n.insert(end.to_owned())
                        && let Some(nbrs) = v_adj.get(end)
                    {
                        for &nb in nbrs {
                            if !seen.contains(nb.name.as_str()) && nb.layer == cur.layer {
                                stack.push(nb);
                            }
                        }
                    }
                }
            }
            let all_pin_to_rail = comp_s.iter().all(|x| {
                let k1 = pin_contact_kind(node_by_name, contacts_i, &x.start);
                let k2 = pin_contact_kind(node_by_name, contacts_i, &x.end);
                matches!(node_by_name.get(x.start.as_str()), Some(node::Kind::Pin(_)))
                    && matches!(node_by_name.get(x.end.as_str()), Some(node::Kind::Pin(_)))
                    && (k1 == Some(contact::Kind::RAIL) || k2 == Some(contact::Kind::RAIL))
            });
            let is_single_escape = comp_s.len() == 1
                && !seg_export_net.contains_key(&comp_s[0].name)
                && ((matches!(
                    node_by_name.get(comp_s[0].start.as_str()),
                    Some(node::Kind::Pin(_))
                ) && matches!(
                    node_by_name.get(comp_s[0].end.as_str()),
                    Some(node::Kind::Via(_))
                )) || (matches!(
                    node_by_name.get(comp_s[0].end.as_str()),
                    Some(node::Kind::Pin(_))
                ) && matches!(
                    node_by_name.get(comp_s[0].start.as_str()),
                    Some(node::Kind::Via(_))
                )));
            let is_same_row_strap = comp_s.len() == 1
                && pin_row(node_by_name, contacts_i, &comp_s[0].start).is_some()
                && pin_row(node_by_name, contacts_i, &comp_s[0].start)
                    == pin_row(node_by_name, contacts_i, &comp_s[0].end);
            if all_pin_to_rail || is_single_escape || is_same_row_strap {
                continue;
            }
            let place = across.find_ro(&comp_s[0].start);
            let cnet = node_net
                .get(&comp_s[0].start)
                .or_else(|| node_net.get(&comp_s[0].end))
                .cloned()
                .unwrap_or_default();
            let exp_net = comp_s
                .iter()
                .find_map(|x| seg_export_net.get(&x.name))
                .cloned()
                .unwrap_or_default();
            let clean =
                clean_ir_col_name(&comp_s[0].name, &cnet, &exp_net, corr_names, net_partner);
            prelim.push((
                clean,
                RawCol {
                    label: String::new(),
                    ir_name: comp_s[0].name.clone(),
                    frame: String::new(),
                    net: cnet,
                    layer: comp_s[0].layer.clone(),
                    place,
                    nodes: comp_n.into_iter().collect(),
                    segs: comp_s.iter().map(|x| x.name.clone()).collect(),
                },
            ));
        }
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (lbl, _) in &prelim {
            *counts.entry(lbl.clone()).or_insert(0) += 1;
        }
        let mut used: BTreeSet<String> = BTreeSet::new();
        let axis_val = centre_nm.unwrap_or(0.0);
        for (lbl, mut rc) in prelim {
            let mut candidate = if counts[&lbl] > 1 {
                let side = if at_nm.get(&rc.place).copied().unwrap_or(0.0) < axis_val {
                    "_L"
                } else {
                    "_R"
                };
                format!("{lbl}{side}")
            } else {
                lbl
            };
            let base = candidate.clone();
            let mut k = 2usize;
            while !used.insert(candidate.clone()) {
                candidate = format!("{base}_{k}");
                k += 1;
            }
            rc.label = candidate.clone();
            for sn in &rc.segs {
                seg_to_col.insert(sn.clone(), candidate.clone());
            }
            raw_cols.push(rc);
        }
    }

    let mut col_of_place: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, c) in raw_cols.iter().enumerate() {
        col_of_place.entry(c.place.clone()).or_insert(idx);
    }

    // Exported columns and horizontal tracks.
    let mut exported_cols: BTreeSet<String> = BTreeSet::new();
    let mut exported_h_places: BTreeMap<String, String> = BTreeMap::new();
    for (sname, enet) in seg_export_net {
        if let Some(cname) = seg_to_col.get(sname) {
            exported_cols.insert(cname.clone());
        } else if let Some(seg) = seg_by_name.get(sname.as_str())
            && matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            )
        {
            exported_h_places.insert(upright.find_ro(&seg.start), enet.clone());
        }
    }
    ColumnsData {
        raw_cols,
        col_of_place,
        exported_cols,
        exported_h_places,
    }
}

pub(super) fn strip_corr_prefix<'a>(name: &'a str, corr_names: &BTreeSet<String>) -> &'a str {
    if let Some((head, rest)) = name.split_once('.')
        && corr_names.contains(head)
    {
        return rest;
    }
    name
}

pub(super) fn clean_ir_col_name(
    ir_name: &str,
    cnet: &str,
    exp_net: &str,
    corr_names: &BTreeSet<String>,
    net_partner: &BTreeMap<String, String>,
) -> String {
    let mut stem = strip_corr_prefix(ir_name, corr_names).to_owned();
    if let Some((prefix, tail)) = stem.rsplit_once('.')
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        stem = prefix.to_owned();
    }
    if let Some(stripped) = stem.strip_suffix("_column") {
        stem = stripped.to_owned();
    }
    if !exp_net.is_empty()
        && (stem == exp_net
            || stem.starts_with(&format!("{exp_net}_"))
            || net_partner
                .get(cnet)
                .is_some_and(|p| stem.starts_with(&format!("{p}_"))))
    {
        return exp_net.to_owned();
    }
    if let Some(partner) = net_partner.get(cnet)
        && (stem == *partner
            || stem.starts_with(&format!("{partner}_"))
            || stem.starts_with(&format!("{partner}.")))
    {
        stem = format!("{cnet}{}", &stem[partner.len()..]);
    }
    if let Some(stripped) = stem.strip_suffix("_lower") {
        stem = stripped.to_owned();
    }
    stem = stem.replace("feedback_spine", "fb");
    if !cnet.is_empty() && !stem.starts_with(cnet) {
        stem = format!("{cnet}.{stem}");
    }
    stem
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{clean_ir_col_name, strip_corr_prefix};

    #[test]
    fn strips_correspondence_prefixes_and_cleans_ir_column_names() {
        let corr = BTreeSet::from(["sym".to_owned()]);
        assert_eq!(strip_corr_prefix("sym.inp_column.0", &corr), "inp_column.0");
        assert_eq!(strip_corr_prefix("other.col", &corr), "other.col");

        let partner = BTreeMap::from([("out_n".to_owned(), "out_p".to_owned())]);
        assert_eq!(
            clean_ir_col_name("sym.out_p_column.0", "out_n", "", &corr, &partner),
            "out_n"
        );
        assert_eq!(
            clean_ir_col_name("sym.out_p_feedback_spine.1", "out_n", "", &corr, &partner),
            "out_n_fb"
        );
        assert_eq!(
            clean_ir_col_name("sym.out_p_col", "out_n", "out_n", &corr, &partner),
            "out_n"
        );
    }
}
