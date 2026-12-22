// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rounds in which the end pads are judged and drawn (`run_rounds`), each
//! among what those before it drew.

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::Rect;
use joined::Joined;
use meeting::spanned;
use relaxed_fill::{COVERED, end_pad_window, notch_fill, on_pin};
use relaxed_room::{
    Failure, Kept, Metal, Near, PLATE_SPACE, Room, WIDE_STUB_SPACE, narrow_corner, near_plate,
    near_wide_stub,
};
use relaxed_widths::mirror;
use tech::Tech;

use super::{
    AMBIGUOUS_IMAGE, CHECKED_SITE, CORNER_NECK, Candidates, Decided, Discover, EndKey, EndPad,
    Found, IMAGE_FILL, IMAGE_PAD_BLOCKED, IMAGE_STATED, Judge, LandingKey, Mirror, NO_IMAGE_PAD,
    NOTCH, Nets, ON_PIN, Options, PARTNER_FILL_STATED, Proposal, SPACING, STATED_FILL, Scoped,
    Stop, add_joined, checked_site_blocks, contested_pads, key_order, match_fills, mirror_groups,
    stated, stated_axes, symmetric, vertical,
};

/// Mutable state carried across rounds of `end_pads_core`.
pub(super) struct RoundState {
    pub(super) near: Near,
    pub(super) joined: Joined,
    pub(super) by_net: Nets,
    pub(super) decided: Decided,
    pub(super) added_shapes: HashSet<Kept>,
    /// Ends whose pad was intentionally withdrawn by `withdrawn_notches`,
    /// never reopened during post-withdrawal re-judging.
    pub(super) withdrawn_keys: HashSet<EndKey>,
    /// Ends whose previously drawn pad was overwritten by a later round's
    /// padless outcome, paired with the rejected replacement pad so
    /// `reconcile_surviving` can revalidate whether the blocker still holds
    /// against the surviving geometry.
    pub(super) replaced_pads: HashMap<EndKey, Kept>,
}

impl RoundState {
    /// Records `outcome` under `k`. When a padless outcome replaces a
    /// previously drawn pad, remembers `rejected_pad` so reconciliation can
    /// keep permanent replacement blockers (such as `lower` against an
    /// obstacle) while revalidating blockers caused by vanished provisional pads.
    fn record(&mut self, k: EndKey, outcome: EndPad, rejected_pad: Option<&Kept>) {
        if outcome.pad.is_some() {
            self.replaced_pads.remove(&k);
        } else if self.decided.get(&k).is_some_and(|prev| prev.pad.is_some())
            && let Some(pad) = rejected_pad
        {
            self.replaced_pads.insert(k.clone(), pad.clone());
        }
        self.decided.insert(k, outcome);
    }
}

/// Spatial indices of all enrolled cuts by net, built lazily if a cascade runs
/// past round 4 (or during post-withdrawal re-judging), supporting both local
/// proximity queries (`by_window`) and component-merge queries (`by_rect`).
#[derive(Default)]
struct EnrolledCutIndex {
    by_window: HashMap<String, (Near, Vec<usize>)>,
    by_rect: HashMap<String, (Near, Vec<usize>)>,
}

impl EnrolledCutIndex {
    fn build(cuts: &[Scoped]) -> EnrolledCutIndex {
        let mut idx = EnrolledCutIndex::default();
        for (i, cut) in cuts.iter().enumerate() {
            idx.insert(i, cut);
        }
        idx
    }

    fn insert(&mut self, cut_idx: usize, cut: &Scoped) {
        let r = spanned(&cut.shape.rect);
        let reach = i64::try_from(end_pad_window(&cut.shape.rect)).unwrap_or(i64::MAX);
        let window = Rect::new(
            r.x0.saturating_sub(reach),
            r.y0.saturating_sub(reach),
            r.x1.saturating_add(reach),
            r.y1.saturating_add(reach),
        );
        let (near, entries) = self.by_window.entry(cut.shape.net.clone()).or_default();
        near.add(Kept {
            layer: String::new(),
            rect: window,
            net: cut.shape.net.clone(),
            relaxed_strip: false,
        });
        entries.push(cut_idx);

        let (rect_near, rect_entries) = self.by_rect.entry(cut.shape.net.clone()).or_default();
        rect_near.add(Kept {
            layer: String::new(),
            rect: r,
            net: cut.shape.net.clone(),
            relaxed_strip: false,
        });
        rect_entries.push(cut_idx);
    }

    fn within_window(&self, net: &str, rect: &Rect, out: &mut Vec<usize>) {
        if let Some((near, entries)) = self.by_window.get(net) {
            for hit in near.indices(&[""], &spanned(rect), 0) {
                out.push(entries[hit]);
            }
        }
    }

    fn overlapping_any(&self, net: &str, rects: &[Rect], cuts: &[Scoped], out: &mut Vec<usize>) {
        let Some((near, entries)) = self.by_rect.get(net) else {
            return;
        };
        for rect in rects {
            let span = spanned(rect);
            for hit in near.indices(&[""], &span, 0) {
                let idx = entries[hit];
                let c = &cuts[idx].shape.rect;
                if rect.x0 < c.x1 && c.x0 < rect.x1 && rect.y0 < c.y1 && c.y0 < rect.y1 {
                    out.push(idx);
                }
            }
        }
    }
}

/// `cut_indices` together with any mirror-image cuts present in `cut_index`.
pub(super) fn expand_mirrors(
    cut_indices: Vec<usize>,
    cuts: &[Scoped],
    cut_index: &HashMap<(String, String, Rect), usize>,
    axes: &[Mirror],
    image_of: &dyn Fn(&str) -> String,
) -> Result<Vec<usize>, Failure> {
    let mut expanded = cut_indices;
    if axes.is_empty() {
        return Ok(expanded);
    }
    let mut i = 0;
    while i < expanded.len() {
        let cut = &cuts[expanded[i]].shape;
        let image_net = image_of(&cut.net);
        for &(axis, center) in axes {
            let reflected = mirror(&cut.rect, axis, center)?;
            let key = (cut.layer.clone(), image_net.clone(), reflected);
            if let Some(&partner) = cut_index.get(&key)
                && !expanded.contains(&partner)
            {
                expanded.push(partner);
            }
        }
        i += 1;
    }
    Ok(expanded)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_rounds<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &mut Vec<Scoped>,
    ordered: &mut Vec<usize>,
    cut_index: &mut HashMap<(String, String, Rect), usize>,
    options: &Options<'_>,
    candidates: &mut dyn Candidates<E>,
    discover: &mut Option<Discover<'_>>,
    state: &mut RoundState,
    is_retry: bool,
    initial_active: Option<Vec<usize>>,
) -> Result<(), Stop<E>> {
    let images = options.images;
    let judge = Judge { room_tech, room };
    let key = |cut: &Scoped, line: &Scoped| -> EndKey {
        (
            cut.shape.clone(),
            line.shape.layer.clone(),
            vertical(&line.shape),
        )
    };
    let axes = stated_axes(&room.bbox, images);
    let image_of = |net: &str| -> String { images.get(net).cloned().unwrap_or_else(|| net.into()) };
    let pad_of = |cut: usize, line: &Scoped, why: &str| EndPad {
        cut,
        line: line.clone(),
        pad: None,
        why: why.into(),
        fills: Vec::new(),
    };
    let fill_stated =
        |line: &Scoped, cut: &Scoped| stated(options.no_notch_fill, line, cut, options.cut_vias);
    // Built lazily if a cascade runs past round 4 (or during post-withdrawal
    // re-judging) so cuts affected locally or via component merges are
    // scheduled without rescanning every enrolled cut.
    let mut enrolled_index: Option<EnrolledCutIndex> = None;
    let mut active_cuts = initial_active;
    let mut round = 0usize;
    loop {
        if round >= 4 + 4 * cuts.len().max(1) {
            break;
        }
        round += 1;
        let scan: Vec<usize> = match &active_cuts {
            Some(active) => active.clone(),
            None => ordered.clone(),
        };
        let mut found: Vec<Found> = Vec::new();
        for number in scan {
            let cut = &cuts[number];
            let shapes = state.by_net.get(&cut.shape.net);
            let cut_view = relaxed_room::view_under(tech, &cut.shape.rect, &state.near)?;
            let cut_tech = cut_view.as_ref().unwrap_or(tech);
            for (line, pad) in candidates.read(cut_tech, number, cut, shapes)? {
                let k = key(cut, &line);
                let fresh = match state.decided.get(&k) {
                    None => true,
                    Some(_) if is_retry && state.withdrawn_keys.contains(&k) => false,
                    Some(outcome) => outcome.line.shape != line.shape,
                };
                if fresh {
                    found.push((number, cut.clone(), line, pad));
                }
            }
        }
        // When a member of a mirror group becomes eligible in a later round or
        // retry, reopen any mirror partner that previously received
        // `NO_IMAGE_PAD` (and was not intentionally withdrawn) so the mirror
        // group is judged together as a unit.
        if !found.is_empty() && !axes.is_empty() {
            let mut in_found: HashSet<EndKey> =
                found.iter().map(|(_, c, l, _)| key(c, l)).collect();
            let mut reopened_cuts: HashSet<usize> = HashSet::new();
            let mut i = 0;
            while i < found.len() {
                let (c_layer, c_net, c_rect, l_layer, l_vert) = {
                    let (_, c, l, _) = &found[i];
                    (
                        c.shape.layer.clone(),
                        c.shape.net.clone(),
                        c.shape.rect,
                        l.shape.layer.clone(),
                        vertical(&l.shape),
                    )
                };
                let image_net = image_of(&c_net);
                for &(axis, center) in &axes {
                    let reflected = mirror(&c_rect, axis, center)?;
                    let Some(&partner_idx) =
                        cut_index.get(&(c_layer.clone(), image_net.clone(), reflected))
                    else {
                        continue;
                    };
                    let partner_cut = &cuts[partner_idx];
                    let partner_key = (partner_cut.shape.clone(), l_layer.clone(), l_vert);
                    if in_found.contains(&partner_key)
                        || state.withdrawn_keys.contains(&partner_key)
                    {
                        continue;
                    }
                    let reopen = state.decided.get(&partner_key).is_some_and(|o| {
                        o.pad.is_none() && matches!(o.why.as_str(), NO_IMAGE_PAD | AMBIGUOUS_IMAGE)
                    });
                    if reopen && reopened_cuts.insert(partner_idx) {
                        let shapes = state.by_net.get(&partner_cut.shape.net);
                        let partner_view =
                            relaxed_room::view_under(tech, &partner_cut.shape.rect, &state.near)?;
                        let partner_tech = partner_view.as_ref().unwrap_or(tech);
                        for (line, pad) in
                            candidates.read(partner_tech, partner_idx, partner_cut, shapes)?
                        {
                            let k = key(partner_cut, &line);
                            if !in_found.contains(&k)
                                && !state.withdrawn_keys.contains(&k)
                                && state.decided.get(&k).is_some_and(|o| {
                                    o.pad.is_none()
                                        && matches!(o.why.as_str(), NO_IMAGE_PAD | AMBIGUOUS_IMAGE)
                                })
                            {
                                in_found.insert(k);
                                found.push((partner_idx, partner_cut.clone(), line, pad));
                            }
                        }
                    }
                }
                i += 1;
            }
            if !reopened_cuts.is_empty() {
                found.sort_by(|(_, ca, la, _), (_, cb, lb, _)| {
                    key_order(&ca.shape, &cb.shape)
                        .then_with(|| la.shape.layer.cmp(&lb.shape.layer))
                        .then_with(|| vertical(&la.shape).cmp(&vertical(&lb.shape)))
                });
            }
        }
        let keys: Vec<LandingKey> = found
            .iter()
            .map(|(_, cut, line, pad)| {
                (
                    cut.shape.net.clone(),
                    cut.shape.layer.clone(),
                    line.shape.layer.clone(),
                    cut.shape.rect,
                    pad.shape.rect,
                )
            })
            .collect();
        let mut mirrored: Vec<Vec<(Mirror, LandingKey)>> = Vec::new();
        for (_, cut, line, pad) in &found {
            let mut each = Vec::new();
            for &(axis, center) in &axes {
                each.push((
                    (axis, center),
                    (
                        image_of(&cut.shape.net),
                        cut.shape.layer.clone(),
                        line.shape.layer.clone(),
                        mirror(&cut.shape.rect, axis, center)?,
                        mirror(&pad.shape.rect, axis, center)?,
                    ),
                ));
            }
            mirrored.push(each);
        }
        let mut proposals: Vec<Proposal> = Vec::new();
        for mirror_group in mirror_groups(&keys, &mirrored) {
            let group: Vec<&Found> = mirror_group.numbers.iter().map(|&n| &found[n]).collect();
            let (_, cut, line, _) = group[0];
            if !mirror_group.closed {
                for (n, c, l, p) in &group {
                    state.record(key(c, l), pad_of(*n, l, AMBIGUOUS_IMAGE), Some(&p.shape));
                }
                continue;
            }
            if group.len() == 1 && image_of(&cut.shape.net) != cut.shape.net {
                state.record(
                    key(cut, line),
                    pad_of(group[0].0, line, NO_IMAGE_PAD),
                    Some(&group[0].3.shape),
                );
                continue;
            }
            let covered: Vec<bool> = group
                .iter()
                .map(|(_, c, l, _)| stated(options.no_end_pads, l, c, options.cut_vias))
                .collect();
            if covered.iter().any(|&c| c) {
                // A member that a statement covers is its; a foreign one, a
                // subcell's, that only its mirror image's statement keeps
                // unpadded is kept by the mirror alone (`IMAGE_STATED`).
                for ((n, c, l, p), own) in group.iter().zip(&covered) {
                    let blocked = *own || (c.scope.is_empty() && l.scope.is_empty());
                    let why = if blocked {
                        options.stated_why
                    } else {
                        IMAGE_STATED
                    };
                    state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                }
                continue;
            }
            // A pad that the metal there already covers needs no drawing, and
            // leaves its mirror image's to its own room.
            let mut whys: Vec<String> = Vec::new();
            for (_, c, l, p) in &group {
                let mut w = relaxed_fill::pad_blocker_with_origin(
                    room_tech,
                    room,
                    l.shape.rect,
                    p.shape.metal(),
                    &state.near,
                )?;
                if w.is_empty() && checked_site_blocks(room, &c.shape, &p.shape) {
                    w = CHECKED_SITE.into();
                }
                whys.push(w);
            }
            let blocked = |whys: &[String]| whys.iter().any(|w| !w.is_empty() && w != COVERED);
            if !blocked(&whys) {
                // The group's pads keep their room from each other too.
                for i in 0..group.len() {
                    for j in 0..group.len() {
                        if i == j || !whys[i].is_empty() {
                            continue;
                        }
                        let (p, other) = (&group[i].3.shape, &group[j].3.shape);
                        if p.net == other.net && narrow_corner(&p.rect, &other.rect) {
                            whys[i] = CORNER_NECK.into();
                            continue;
                        }
                        let why = relaxed_room::pair_blocker(
                            room_tech,
                            room,
                            p.metal(),
                            other.metal(),
                            &state.near,
                        )?;
                        if !why.is_empty() && why != PLATE_SPACE && why != WIDE_STUB_SPACE {
                            whys[i] = SPACING.into();
                        }
                    }
                }
            }
            if blocked(&whys) {
                for ((n, c, l, p), why) in group.iter().zip(&whys) {
                    let why = if why.is_empty() {
                        IMAGE_PAD_BLOCKED
                    } else {
                        why.as_str()
                    };
                    state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                }
                continue;
            }
            let mut proposal = Proposal {
                members: group
                    .iter()
                    .zip(&whys)
                    .map(|((n, c, l, p), why)| (*n, c.clone(), l.clone(), p.clone(), why.clone()))
                    .collect(),
                fills: Vec::new(),
                axes: mirror_group.axes.clone(),
                cluster: None,
                partnered: BTreeSet::new(),
            };
            let drawn = proposal.drawn();
            let (fills, why) = notch_fill(room_tech, room, &drawn, &state.near, &mut state.joined)?;
            let mut why = if why.is_empty() {
                why
            } else {
                format!("{NOTCH}{why}")
            };
            if why.is_empty()
                && fills.iter().any(|f| {
                    group
                        .iter()
                        .any(|(_, c, _, _)| checked_site_blocks(room, &c.shape, f))
                })
            {
                why = CHECKED_SITE.into();
            }
            if why.is_empty() && options.keep_pins {
                let metals: Vec<Metal<'_>> = drawn.iter().chain(&fills).map(Kept::metal).collect();
                if on_pin(room, &metals) {
                    why = ON_PIN.into();
                }
            }
            if why.is_empty() && !fills.is_empty() {
                let kept: Vec<bool> = group.iter().map(|(_, c, l, _)| fill_stated(l, c)).collect();
                if kept.iter().any(|&k| k) {
                    // A member that the statement covers is its; a foreign one
                    // that only its image's statement keeps unfilled is kept
                    // by its partner (`PARTNER_FILL_STATED`).
                    for ((n, c, l, p), own) in group.iter().zip(&kept) {
                        let held = *own || (c.scope.is_empty() && l.scope.is_empty());
                        let why = if held {
                            STATED_FILL
                        } else {
                            PARTNER_FILL_STATED
                        };
                        state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                    }
                    continue;
                }
                if !symmetric(&fills, &proposal.axes)? {
                    why = IMAGE_FILL.into();
                }
            }
            if why.is_empty() {
                for p in &drawn {
                    if near_plate(room_tech, room, &p.layer, &[p.rect], &state.near)? {
                        why = PLATE_SPACE.into();
                        break;
                    }
                }
            }
            if why.is_empty() {
                for p in &drawn {
                    if near_wide_stub(room_tech, room, p.metal(), &[p.rect], &state.near)? {
                        why = WIDE_STUB_SPACE.into();
                        break;
                    }
                }
            }
            if !why.is_empty() {
                for (n, c, l, p) in &group {
                    state.record(key(c, l), pad_of(*n, l, &why), Some(&p.shape));
                }
                continue;
            }
            proposal.fills = fills;
            proposals.push(proposal);
        }
        let mut contested = contested_pads(
            &judge,
            &mut proposals,
            &state.near,
            &mut state.joined,
            &fill_stated,
        )?;
        if options.keep_pins {
            // A cluster's fill too keeps off its net's pins.
            for (number, proposal) in proposals.iter().enumerate() {
                let metals: Vec<Metal<'_>> = proposal.fills.iter().map(Kept::metal).collect();
                if !contested.contains_key(&number) && on_pin(room, &metals) {
                    contested.insert(number, ON_PIN.into());
                }
            }
        }
        match_fills(
            &proposals,
            &mut contested,
            options.matched_groups,
            options.match_pads,
        );
        let mut added = false;
        let mut newly_ordered = false;
        let mut next_affected: Vec<usize> = Vec::new();
        // A cluster's fill is on each of its proposals, and drawn once.
        let mut filled: HashSet<Kept> = HashSet::new();
        for (number, proposal) in proposals.iter().enumerate() {
            let left = contested.get(&number);
            for (i, (n, c, l, p, why)) in proposal.members.iter().enumerate() {
                let outcome = match left {
                    Some(left) => {
                        let left = if left == STATED_FILL && proposal.partnered.contains(&i) {
                            PARTNER_FILL_STATED
                        } else {
                            left.as_str()
                        };
                        pad_of(*n, l, left)
                    }
                    None if !why.is_empty() => pad_of(*n, l, why),
                    None => EndPad {
                        cut: *n,
                        line: l.clone(),
                        pad: Some(p.clone()),
                        why: String::new(),
                        fills: proposal.fills.clone(),
                    },
                };
                state.record(key(c, l), outcome, Some(&p.shape));
            }
            if left.is_none() {
                let fresh: Vec<Kept> = proposal
                    .fills
                    .iter()
                    .filter(|f| !filled.contains(*f))
                    .cloned()
                    .collect();
                filled.extend(fresh.iter().cloned());
                for shape in proposal
                    .pads()
                    .into_iter()
                    .chain(fresh.into_iter().map(Scoped::made))
                {
                    state.added_shapes.insert(shape.shape.clone());
                    add_joined(tech, &mut state.joined, &shape.shape);
                    state.near.add(shape.shape.clone());
                    if let Some(discover) = discover.as_deref_mut() {
                        for found_cut in discover(&shape.shape) {
                            let cut_key = (
                                found_cut.shape.layer.clone(),
                                found_cut.shape.net.clone(),
                                found_cut.shape.rect,
                            );
                            let idx = match cut_index.get(&cut_key) {
                                Some(&idx) => idx,
                                None => {
                                    let idx = cuts.len();
                                    if let Some(enrolled) = enrolled_index.as_mut() {
                                        enrolled.insert(idx, &found_cut);
                                    }
                                    cuts.push(found_cut);
                                    cut_index.insert(cut_key, idx);
                                    ordered.push(idx);
                                    newly_ordered = true;
                                    idx
                                }
                            };
                            next_affected.push(idx);
                        }
                    }
                    let track_late = round >= 4 || is_retry;
                    let shape_net = shape.shape.net.clone();
                    let shape_rect = shape.shape.rect;
                    let merged = state.by_net.push_checking_merge(shape, track_late);
                    if track_late {
                        let enrolled =
                            enrolled_index.get_or_insert_with(|| EnrolledCutIndex::build(cuts));
                        enrolled.within_window(&shape_net, &shape_rect, &mut next_affected);
                        if let Some(merged_rects) = merged {
                            enrolled.overlapping_any(
                                &shape_net,
                                &merged_rects,
                                cuts,
                                &mut next_affected,
                            );
                        }
                    }
                    added = true;
                }
            }
        }
        if newly_ordered {
            ordered.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
        }
        if !added {
            break;
        }
        if round >= 4 || is_retry {
            if next_affected.is_empty() {
                break;
            }
            let mut expanded = expand_mirrors(next_affected, cuts, cut_index, &axes, &image_of)?;
            expanded.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
            expanded.dedup();
            active_cuts = Some(expanded);
        }
    }
    Ok(())
}
