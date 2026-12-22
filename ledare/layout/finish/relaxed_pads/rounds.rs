// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rounds in which the end pads are judged and drawn (`Rounds::run`), each
//! among what those before it drew: the landings to judge, a proposal of each
//! group of them that mirroring joins, the proposals that contest each other's
//! room, then the rest drawn, whose metal may leave further cuts to judge.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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
    Found, IMAGE_FILL, IMAGE_PAD_BLOCKED, IMAGE_STATED, Judge, LandingKey, Mirror, MirrorGroup,
    NO_IMAGE_PAD, NOTCH, Nets, ON_PIN, Options, PARTNER_FILL_STATED, Proposal, SPACING,
    STATED_FILL, Scoped, Stop, add_joined, checked_site_blocks, contested_pads, end_key, key_order,
    match_fills, mirror_groups, stated, stated_axes, symmetric, vertical,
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

    /// Records that the end at a found landing goes without its pad, and
    /// why.
    fn leave_bare(&mut self, (number, cut, line, pad): &Found, why: &str) {
        self.record(
            end_key(cut, line),
            bare(*number, line, why),
            Some(&pad.shape),
        );
    }

    /// Records the outcome of each member of `proposal`: `left`, why the
    /// proposal goes without; else the member's own why; else its pad, with
    /// the proposal's fills.
    fn settle(&mut self, proposal: &Proposal, left: Option<&str>) {
        for (i, (number, cut, line, pad, why)) in proposal.members.iter().enumerate() {
            let outcome = match left {
                Some(STATED_FILL) if proposal.partnered.contains(&i) => {
                    bare(*number, line, PARTNER_FILL_STATED)
                }
                Some(left) => bare(*number, line, left),
                None if !why.is_empty() => bare(*number, line, why),
                None => EndPad {
                    cut: *number,
                    line: line.clone(),
                    pad: Some(pad.clone()),
                    why: String::new(),
                    fills: proposal.fills.clone(),
                },
            };
            self.record(end_key(cut, line), outcome, Some(&pad.shape));
        }
    }
}

/// The outcome of the end of `line` at the cut `cut`, by its place, that
/// goes without a pad, and why.
fn bare(cut: usize, line: &Scoped, why: &str) -> EndPad {
    EndPad {
        cut,
        line: line.clone(),
        pad: None,
        why: why.into(),
        fills: Vec::new(),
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

/// A cut's key among the cuts: its layer, its net and its rectangle.
type CutKey = (String, String, Rect);

fn cut_key(cut: &Scoped) -> CutKey {
    (
        cut.shape.layer.clone(),
        cut.shape.net.clone(),
        cut.shape.rect,
    )
}

/// Whether a pad of a group whose pads' blockers are `whys` has no room; one
/// that the metal there already covers needs none.
fn blocked(whys: &[String]) -> bool {
    whys.iter().any(|w| !w.is_empty() && w != COVERED)
}

/// What the rounds of a call of the end pads read: the rules (`tech` of the
/// landings and the pieces, `room_tech` of the room), the room, the options
/// and the landings' reading; and its cuts, which grow as `discover` finds
/// foreign ones that a pad or a fill reaches.
pub(super) struct Rounds<'a, E> {
    tech: &'a Tech,
    room_tech: &'a Tech,
    room: &'a Room,
    options: &'a Options<'a>,
    pub(super) candidates: &'a mut dyn Candidates<E>,
    discover: Option<Discover<'a>>,
    pub(super) cuts: &'a mut Vec<Scoped>,
    /// The cuts' places in `key_order`'s order, and each cut's by its key,
    /// the last's where several are alike.
    pub(super) ordered: Vec<usize>,
    cut_index: HashMap<CutKey, usize>,
    axes: Vec<Mirror>,
}

impl<'a, E> Rounds<'a, E> {
    pub(super) fn of(
        tech: &'a Tech,
        room_tech: &'a Tech,
        room: &'a Room,
        options: &'a Options<'a>,
        cuts: &'a mut Vec<Scoped>,
        candidates: &'a mut dyn Candidates<E>,
        discover: Option<Discover<'a>>,
    ) -> Rounds<'a, E> {
        let mut ordered: Vec<usize> = (0..cuts.len()).collect();
        ordered.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
        let cut_index = cuts
            .iter()
            .enumerate()
            .map(|(i, c)| (cut_key(c), i))
            .collect();
        Rounds {
            tech,
            room_tech,
            room,
            options,
            candidates,
            discover,
            cuts,
            ordered,
            cut_index,
            axes: stated_axes(&room.bbox, options.images),
        }
    }

    /// Judges and draws round by round into `state` until a round draws
    /// nothing or leaves no cut to judge again: every cut in each of the
    /// first four rounds, then those that the round before affected. Of a
    /// `retry`, the judging again after `withdrawn_notches`, only the cuts
    /// that it gives, then the affected ones from the first round on.
    pub(super) fn run(
        &mut self,
        state: &mut RoundState,
        retry: Option<Vec<usize>>,
    ) -> Result<(), Stop<E>> {
        let is_retry = retry.is_some();
        // Built lazily if a cascade runs past round 4 (or during post-withdrawal
        // re-judging) so cuts affected locally or via component merges are
        // scheduled without rescanning every enrolled cut.
        let mut enrolled: Option<EnrolledCutIndex> = None;
        let mut active_cuts = retry;
        let mut round = 0usize;
        while round < 4 + 4 * self.cuts.len().max(1) {
            round += 1;
            let late = round >= 4 || is_retry;
            let scan = active_cuts.take().unwrap_or_else(|| self.ordered.clone());
            let mut found = self.fresh_landings(state, &scan)?;
            self.reopen_images(state, &mut found)?;
            let mut proposals = self.proposals(state, &found)?;
            let contested = self.contested(state, &mut proposals)?;
            let Some(affected) = self.draw(state, &proposals, &contested, late, &mut enrolled)
            else {
                break;
            };
            if late {
                if affected.is_empty() {
                    break;
                }
                active_cuts = Some(self.scheduled(affected)?);
            }
        }
        Ok(())
    }

    /// `net`'s mirror image, itself where it has none.
    fn image_of(&self, net: &str) -> String {
        self.options
            .images
            .get(net)
            .cloned()
            .unwrap_or_else(|| net.into())
    }

    /// Whether a statement keeps the notches of `line`'s pad at `cut`
    /// unfilled.
    fn fill_stated(&self, line: &Scoped, cut: &Scoped) -> bool {
        stated(self.options.no_notch_fill, line, cut, self.options.cut_vias)
    }

    /// `cut_indices` together with any mirror-image cuts among the cuts, in
    /// the order in which a round judges them.
    pub(super) fn scheduled(&self, cut_indices: Vec<usize>) -> Result<Vec<usize>, Failure> {
        let mut expanded = cut_indices;
        let mut i = 0;
        while i < expanded.len() {
            let cut = &self.cuts[expanded[i]].shape;
            let image_net = self.image_of(&cut.net);
            for &(axis, center) in &self.axes {
                let reflected = mirror(&cut.rect, axis, center)?;
                let key = (cut.layer.clone(), image_net.clone(), reflected);
                if let Some(&partner) = self.cut_index.get(&key)
                    && !expanded.contains(&partner)
                {
                    expanded.push(partner);
                }
            }
            i += 1;
        }
        expanded.sort_by(|&a, &b| key_order(&self.cuts[a].shape, &self.cuts[b].shape));
        expanded.dedup();
        Ok(expanded)
    }

    /// The landings at the cut `number` among its net's shapes as drawn so
    /// far, by the view under the markers over the cut.
    fn landings(
        &mut self,
        state: &RoundState,
        number: usize,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<E>> {
        let cut = &self.cuts[number];
        let shapes = state.by_net.get(&cut.shape.net);
        let cut_view = relaxed_room::view_under(self.tech, &cut.shape.rect, &state.near)?;
        let cut_tech = cut_view.as_ref().unwrap_or(self.tech);
        self.candidates.read(cut_tech, number, cut, shapes)
    }

    /// The landings at the cuts `scan` that no round has decided, or whose
    /// line has grown since; none of an end whose pad was withdrawn.
    fn fresh_landings(
        &mut self,
        state: &RoundState,
        scan: &[usize],
    ) -> Result<Vec<Found>, Stop<E>> {
        let mut found: Vec<Found> = Vec::new();
        for &number in scan {
            for (line, pad) in self.landings(state, number)? {
                let cut = &self.cuts[number];
                let k = end_key(cut, &line);
                let fresh = match state.decided.get(&k) {
                    None => true,
                    Some(_) if state.withdrawn_keys.contains(&k) => false,
                    Some(outcome) => outcome.line.shape != line.shape,
                };
                if fresh {
                    found.push((number, cut.clone(), line, pad));
                }
            }
        }
        Ok(found)
    }

    /// When a member of a mirror group becomes eligible in a later round or
    /// retry, reopen any mirror partner that previously received
    /// `NO_IMAGE_PAD` (and was not intentionally withdrawn) so the mirror
    /// group is judged together as a unit.
    fn reopen_images(&mut self, state: &RoundState, found: &mut Vec<Found>) -> Result<(), Stop<E>> {
        if found.is_empty() || self.axes.is_empty() {
            return Ok(());
        }
        let axes = self.axes.clone();
        let unpaired = |k: &EndKey| {
            state.decided.get(k).is_some_and(|o| {
                o.pad.is_none() && matches!(o.why.as_str(), NO_IMAGE_PAD | AMBIGUOUS_IMAGE)
            })
        };
        let mut in_found: HashSet<EndKey> =
            found.iter().map(|(_, c, l, _)| end_key(c, l)).collect();
        let mut reopened_cuts: HashSet<usize> = HashSet::new();
        let mut i = 0;
        while i < found.len() {
            let (cut, line_layer, line_vertical) = {
                let (_, c, l, _) = &found[i];
                (c.shape.clone(), l.shape.layer.clone(), vertical(&l.shape))
            };
            let image_net = self.image_of(&cut.net);
            for &(axis, center) in &axes {
                let reflected = mirror(&cut.rect, axis, center)?;
                let Some(&partner) =
                    self.cut_index
                        .get(&(cut.layer.clone(), image_net.clone(), reflected))
                else {
                    continue;
                };
                let partner_key = (
                    self.cuts[partner].shape.clone(),
                    line_layer.clone(),
                    line_vertical,
                );
                if in_found.contains(&partner_key) || state.withdrawn_keys.contains(&partner_key) {
                    continue;
                }
                if !unpaired(&partner_key) || !reopened_cuts.insert(partner) {
                    continue;
                }
                let partner_cut = self.cuts[partner].clone();
                for (line, pad) in self.landings(state, partner)? {
                    let k = end_key(&partner_cut, &line);
                    if !in_found.contains(&k) && !state.withdrawn_keys.contains(&k) && unpaired(&k)
                    {
                        in_found.insert(k);
                        found.push((partner, partner_cut.clone(), line, pad));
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
        Ok(())
    }

    /// The landings `found`, by their places, in the groups that mirroring
    /// joins.
    fn mirrored(&self, found: &[Found]) -> Result<Vec<MirrorGroup>, Failure> {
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
        let mut images: Vec<Vec<(Mirror, LandingKey)>> = Vec::new();
        for (_, cut, line, pad) in found {
            let mut each = Vec::new();
            for &(axis, center) in &self.axes {
                each.push((
                    (axis, center),
                    (
                        self.image_of(&cut.shape.net),
                        cut.shape.layer.clone(),
                        line.shape.layer.clone(),
                        mirror(&cut.shape.rect, axis, center)?,
                        mirror(&pad.shape.rect, axis, center)?,
                    ),
                ));
            }
            images.push(each);
        }
        Ok(mirror_groups(&keys, &images))
    }

    /// A proposal of each group of `found` that mirroring joins and that has
    /// room among what is drawn so far, in the groups' order; the outcome of
    /// each landing of the others recorded.
    fn proposals(&self, state: &mut RoundState, found: &[Found]) -> Result<Vec<Proposal>, Failure> {
        let mut proposals: Vec<Proposal> = Vec::new();
        for mirrored in self.mirrored(found)? {
            let group: Vec<&Found> = mirrored.numbers.iter().map(|&n| &found[n]).collect();
            if !self.left_unjudged(state, &mirrored, &group)
                && let Some(proposal) = self.proposal(state, &mirrored, &group)?
            {
                proposals.push(proposal);
            }
        }
        Ok(proposals)
    }

    /// Whether `group` goes without pads whatever its room, its outcomes
    /// recorded: its images don't close under the mirrors, it lacks its one
    /// landing's image, or a statement keeps a member unpadded.
    fn left_unjudged(
        &self,
        state: &mut RoundState,
        mirrored: &MirrorGroup,
        group: &[&Found],
    ) -> bool {
        if !mirrored.closed {
            for landing in group {
                state.leave_bare(landing, AMBIGUOUS_IMAGE);
            }
            return true;
        }
        let net = &group[0].1.shape.net;
        if group.len() == 1 && self.image_of(net) != *net {
            state.leave_bare(group[0], NO_IMAGE_PAD);
            return true;
        }
        let covered: Vec<bool> = group
            .iter()
            .map(|(_, c, l, _)| stated(self.options.no_end_pads, l, c, self.options.cut_vias))
            .collect();
        if !covered.iter().any(|&c| c) {
            return false;
        }
        // A member that a statement covers is its; a foreign one, a
        // subcell's, that only its mirror image's statement keeps
        // unpadded is kept by the mirror alone (`IMAGE_STATED`).
        for (landing, own) in group.iter().zip(&covered) {
            let (_, c, l, _) = landing;
            let blocked = *own || (c.scope.is_empty() && l.scope.is_empty());
            let why = if blocked {
                self.options.stated_why
            } else {
                IMAGE_STATED
            };
            state.leave_bare(landing, why);
        }
        true
    }

    /// The proposal of `group`, with the fill that closes its notches; None,
    /// its outcomes recorded, where a pad or the fill has no room.
    fn proposal(
        &self,
        state: &mut RoundState,
        mirrored: &MirrorGroup,
        group: &[&Found],
    ) -> Result<Option<Proposal>, Failure> {
        let whys = self.pad_blockers(state, group)?;
        if blocked(&whys) {
            for (landing, why) in group.iter().zip(&whys) {
                let why = if why.is_empty() {
                    IMAGE_PAD_BLOCKED
                } else {
                    why.as_str()
                };
                state.leave_bare(landing, why);
            }
            return Ok(None);
        }
        let mut proposal = Proposal {
            members: group
                .iter()
                .zip(&whys)
                .map(|((n, c, l, p), why)| (*n, c.clone(), l.clone(), p.clone(), why.clone()))
                .collect(),
            fills: Vec::new(),
            axes: mirrored.axes.clone(),
            cluster: None,
            partnered: BTreeSet::new(),
        };
        let drawn = proposal.drawn();
        let (fills, mut why) = self.fills(state, group, &drawn)?;
        if why.is_empty() && !fills.is_empty() {
            if self.fill_left_out(state, group) {
                return Ok(None);
            }
            if !symmetric(&fills, &proposal.axes)? {
                why = IMAGE_FILL.into();
            }
        }
        if why.is_empty() {
            why = self.plate_or_stub(state, &drawn)?.into();
        }
        if !why.is_empty() {
            for landing in group {
                state.leave_bare(landing, &why);
            }
            return Ok(None);
        }
        proposal.fills = fills;
        Ok(Some(proposal))
    }

    /// Why each pad of `group` isn't drawn: "" of one that has room,
    /// `COVERED` of one that the metal there already covers, which needs no
    /// drawing, and leaves its mirror image's to its own room.
    fn pad_blockers(&self, state: &RoundState, group: &[&Found]) -> Result<Vec<String>, Failure> {
        let (room_tech, room) = (self.room_tech, self.room);
        let mut whys: Vec<String> = Vec::new();
        for (_, c, l, p) in group {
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
        if blocked(&whys) {
            return Ok(whys);
        }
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
        Ok(whys)
    }

    /// The fill that closes the notches that the pads `drawn` of `group`
    /// would leave, and why it can't: a notch that it can't close, a checked
    /// child's site, or, where the options keep pins, a pin of its net.
    fn fills(
        &self,
        state: &mut RoundState,
        group: &[&Found],
        drawn: &[Kept],
    ) -> Result<(Vec<Kept>, String), Failure> {
        let (fills, why) = notch_fill(
            self.room_tech,
            self.room,
            drawn,
            &state.near,
            &mut state.joined,
        )?;
        if !why.is_empty() {
            return Ok((fills, format!("{NOTCH}{why}")));
        }
        if fills.iter().any(|f| {
            group
                .iter()
                .any(|(_, c, _, _)| checked_site_blocks(self.room, &c.shape, f))
        }) {
            return Ok((fills, CHECKED_SITE.into()));
        }
        if self.options.keep_pins {
            let metals: Vec<Metal<'_>> = drawn.iter().chain(&fills).map(Kept::metal).collect();
            if on_pin(self.room, &metals) {
                return Ok((fills, ON_PIN.into()));
            }
        }
        Ok((fills, String::new()))
    }

    /// Whether a statement keeps the notches of a pad of `group` unfilled,
    /// so that the group goes without, its outcomes recorded.
    fn fill_left_out(&self, state: &mut RoundState, group: &[&Found]) -> bool {
        let kept: Vec<bool> = group
            .iter()
            .map(|(_, c, l, _)| self.fill_stated(l, c))
            .collect();
        if !kept.iter().any(|&k| k) {
            return false;
        }
        // A member that the statement covers is its; a foreign one
        // that only its image's statement keeps unfilled is kept
        // by its partner (`PARTNER_FILL_STATED`).
        for (landing, own) in group.iter().zip(&kept) {
            let (_, c, l, _) = landing;
            let held = *own || (c.scope.is_empty() && l.scope.is_empty());
            let why = if held {
                STATED_FILL
            } else {
                PARTNER_FILL_STATED
            };
            state.leave_bare(landing, why);
        }
        true
    }

    /// Why the pads `drawn` stand too near a MIM plate or, where none does,
    /// a wide piece's stub; "" where none stands near either.
    fn plate_or_stub(&self, state: &RoundState, drawn: &[Kept]) -> Result<&'static str, Failure> {
        for p in drawn {
            if near_plate(self.room_tech, self.room, &p.layer, &[p.rect], &state.near)? {
                return Ok(PLATE_SPACE);
            }
        }
        for p in drawn {
            if near_wide_stub(self.room_tech, self.room, p.metal(), &[p.rect], &state.near)? {
                return Ok(WIDE_STUB_SPACE);
            }
        }
        Ok("")
    }

    /// The proposals, by their places, that go without, each with why: those
    /// that contest each other's room, those whose cluster's fill meets a
    /// pin where the options keep pins, and those that a matched group's
    /// members don't take alike. Each of the rest takes its cluster's fill.
    fn contested(
        &self,
        state: &mut RoundState,
        proposals: &mut [Proposal],
    ) -> Result<BTreeMap<usize, String>, Failure> {
        let judge = Judge {
            room_tech: self.room_tech,
            room: self.room,
        };
        let mut contested = contested_pads(
            &judge,
            proposals,
            &state.near,
            &mut state.joined,
            &|line, cut| self.fill_stated(line, cut),
        )?;
        if self.options.keep_pins {
            // A cluster's fill too keeps off its net's pins.
            for (number, proposal) in proposals.iter().enumerate() {
                let metals: Vec<Metal<'_>> = proposal.fills.iter().map(Kept::metal).collect();
                if !contested.contains_key(&number) && on_pin(self.room, &metals) {
                    contested.insert(number, ON_PIN.into());
                }
            }
        }
        match_fills(
            proposals,
            &mut contested,
            self.options.matched_groups,
            self.options.match_pads,
        );
        Ok(contested)
    }

    /// Draws the pads and the fills of the `proposals` that aren't
    /// `contested` and records every proposal's outcomes: the cuts that what
    /// it drew affects, by their places (`draw_shape`), or None where it
    /// drew nothing.
    fn draw(
        &mut self,
        state: &mut RoundState,
        proposals: &[Proposal],
        contested: &BTreeMap<usize, String>,
        late: bool,
        enrolled: &mut Option<EnrolledCutIndex>,
    ) -> Option<Vec<usize>> {
        let cuts_before = self.cuts.len();
        let mut added = false;
        let mut affected: Vec<usize> = Vec::new();
        // A cluster's fill is on each of its proposals, and drawn once.
        let mut filled: HashSet<Kept> = HashSet::new();
        for (number, proposal) in proposals.iter().enumerate() {
            let left = contested.get(&number);
            state.settle(proposal, left.map(String::as_str));
            if left.is_some() {
                continue;
            }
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
                self.draw_shape(state, shape, late, enrolled, &mut affected);
                added = true;
            }
        }
        if self.cuts.len() > cuts_before {
            let cuts = &self.cuts;
            self.ordered
                .sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
        }
        added.then_some(affected)
    }

    /// Draws a pad or a fill, and adds to `affected` the cuts that it
    /// affects: the foreign ones that it reaches (`discover`) and, where
    /// `late`, the enrolled ones near it and those on the pieces that it
    /// joins.
    fn draw_shape(
        &mut self,
        state: &mut RoundState,
        shape: Scoped,
        late: bool,
        enrolled: &mut Option<EnrolledCutIndex>,
        affected: &mut Vec<usize>,
    ) {
        state.added_shapes.insert(shape.shape.clone());
        add_joined(self.tech, &mut state.joined, &shape.shape);
        state.near.add(shape.shape.clone());
        let found = self
            .discover
            .as_deref_mut()
            .map_or_else(Vec::new, |discover| discover(&shape.shape));
        for cut in found {
            affected.push(self.enroll(cut, enrolled.as_mut()));
        }
        let net = shape.shape.net.clone();
        let rect = shape.shape.rect;
        let merged = state.by_net.push_checking_merge(shape, late);
        if late {
            let enrolled = enrolled.get_or_insert_with(|| EnrolledCutIndex::build(self.cuts));
            enrolled.within_window(&net, &rect, affected);
            if let Some(merged_rects) = merged {
                enrolled.overlapping_any(&net, &merged_rects, self.cuts, affected);
            }
        }
    }

    /// The place of `cut` among the cuts, added after them, unordered, where
    /// none has its key.
    fn enroll(&mut self, cut: Scoped, enrolled: Option<&mut EnrolledCutIndex>) -> usize {
        let key = cut_key(&cut);
        if let Some(&idx) = self.cut_index.get(&key) {
            return idx;
        }
        let idx = self.cuts.len();
        if let Some(enrolled) = enrolled {
            enrolled.insert(idx, &cut);
        }
        self.cuts.push(cut);
        self.cut_index.insert(key, idx);
        self.ordered.push(idx);
        idx
    }
}
