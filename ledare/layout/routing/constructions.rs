// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The construction catalogue (proposals/done/lowering_construction_choices.md,
//! §1; constructions.proto), read from constructions.txtpb as the build
//! compiled it, checked whole (`validate_catalogue`) and instantiated into
//! the graph's sites (`site`), their images under the graph's
//! correspondences (`images`, `self_image`) and the plain construction that
//! a placement outside a family's envelope takes (`fallback`). It holds no
//! PDK figure: a writer gives it the escape layer's pitch for the envelope
//! (`envelope_nm`), and the lowering solves which alternative fits.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use buffa::{EnumValue, MessageField};
use constructions_rust_proto::ledare::routing::construction::Intent;
use constructions_rust_proto::ledare::routing::construction_envelope::Axis;
use constructions_rust_proto::ledare::routing::{
    Construction, ConstructionCatalogue, ConstructionFamily, ConstructionImage,
    ConstructionSegment, ConstructionSymmetry, ConstructionVia,
};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::cover_edge::Side as Edge;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{self as graph, CoverEdge, CoverRect};
use ledare_literals::quoted;

/// The catalogue's bytes, constructions.txtpb as the build compiled it.
static BYTES: &[u8] = include_bytes!(env!("CONSTRUCTIONS"));

/// Two rows' joins facing each other across a wire that keeps one
/// unconditional run.
pub const ON_TRACK: &str = "opposing_joins_on_track";

/// Two rows' joins of a wire that joins them alone.
pub const DIRECT: &str = "opposing_joins_direct";

/// Two rows of capacitor units' feet facing each other across a wire that
/// keeps one unconditional run, each leaving its plate by a stub on the
/// bottom plates' metal.
pub const FEET_ON_TRACK: &str = "facing_feet_on_track";

/// One join's escape up to a track two metals or more above its pin, by one
/// stacked via or by two that step on the metal between.
pub const STEPPED_VIA_STACK: &str = "stepped_via_stack";

/// A strap's landing on a rail's end beyond which the rail is taken on to a
/// column that the strap doesn't list, standing under the strap's run.
pub const RAIL_END: &str = "rail_end_strap_join";

/// The transforms of which each family states its map onto itself.
pub const TRANSFORMS: [Transform; 3] = [
    Transform::MIRROR_X,
    Transform::MIRROR_Y,
    Transform::HALF_TURN,
];

/// The catalogue, read and checked once: the shipped catalogue's refusal
/// where it is malformed, which its tests hold it never is.
pub fn catalogue() -> Result<&'static ConstructionCatalogue, String> {
    static READ: OnceLock<Result<ConstructionCatalogue, String>> = OnceLock::new();
    READ.get_or_init(|| {
        let catalogue = build_decode::decode::<ConstructionCatalogue>(BYTES)
            .map_err(|e| format!("the construction catalogue doesn't read: {e}"))?;
        validate_catalogue(&catalogue)?;
        Ok(catalogue)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The catalogue's family `name`.
pub fn family(name: &str) -> Result<&'static ConstructionFamily, String> {
    catalogue()?
        .families
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("the catalogue has no family {}", quoted(name)))
}

/// Whether `name` is plain: nonempty and without a `$`, which marks a slot.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains('$')
}

/// Of a family of one join, the way that `alternative`'s one segment at the
/// pin leaves it: `DOWN` of a pin above its track, `UP` of one below it.
/// `None` where the family joins two, or the alternative has no such one
/// segment.
pub fn pin_escape(family: &ConstructionFamily, alternative: &Construction) -> Option<Direction> {
    let slots = family.slots.as_option()?;
    let [pin] = slots.pins.as_slice() else {
        return None;
    };
    let pin = format!("${pin}");
    let mut at = alternative
        .segments
        .iter()
        .filter(|s| s.start == pin || s.end == pin);
    let s = at.next()?;
    if at.next().is_some() {
        return None;
    }
    let d = s.direction.as_known()?;
    Some(if s.start == pin { d } else { reversed(d) })
}

/// `catalogue` refused where any family is (`validate_family`) or two
/// share a name.
pub fn validate_catalogue(catalogue: &ConstructionCatalogue) -> Result<(), String> {
    let mut names = HashSet::new();
    for family in &catalogue.families {
        validate_family(family)?;
        if !names.insert(family.name.as_str()) {
            return Err(format!(
                "the family {} comes twice in the catalogue",
                quoted(&family.name)
            ));
        }
    }
    Ok(())
}

/// Whether `transform` exchanges the upper and lower rows.
pub fn swaps_rows(transform: Transform) -> bool {
    matches!(transform, Transform::MIRROR_Y | Transform::HALF_TURN)
}

/// Whether `transform` exchanges left and right.
pub fn swaps_sides(transform: Transform) -> bool {
    matches!(transform, Transform::MIRROR_X | Transform::HALF_TURN)
}

/// A segment's direction under `transform`.
pub fn direction_under(transform: Transform, d: Direction) -> Direction {
    let (sides, rows) = (swaps_sides(transform), swaps_rows(transform));
    match d {
        Direction::RIGHT if sides => Direction::LEFT,
        Direction::LEFT if sides => Direction::RIGHT,
        Direction::UP if rows => Direction::DOWN,
        Direction::DOWN if rows => Direction::UP,
        other => other,
    }
}

/// The reverse of a direction.
fn reversed(d: Direction) -> Direction {
    match d {
        Direction::RIGHT => Direction::LEFT,
        Direction::LEFT => Direction::RIGHT,
        Direction::UP => Direction::DOWN,
        Direction::DOWN => Direction::UP,
        other => other,
    }
}

/// A cover edge's side under `transform`.
fn edge_under(transform: Transform, side: Edge) -> Edge {
    let (sides, rows) = (swaps_sides(transform), swaps_rows(transform));
    match side {
        Edge::LEFT if sides => Edge::RIGHT,
        Edge::RIGHT if sides => Edge::LEFT,
        Edge::BOTTOM if rows => Edge::TOP,
        Edge::TOP if rows => Edge::BOTTOM,
        other => other,
    }
}

/// An intent under `transform`: reaching from one row, that from the row
/// that it maps onto.
pub fn intent_under(transform: Transform, intent: Intent) -> Intent {
    match intent {
        Intent::REACH_FROM_UPPER_ALLOWED if swaps_rows(transform) => {
            Intent::REACH_FROM_LOWER_ALLOWED
        }
        Intent::REACH_FROM_LOWER_ALLOWED if swaps_rows(transform) => {
            Intent::REACH_FROM_UPPER_ALLOWED
        }
        other => other,
    }
}

/// A slot of `family` under `transform`: of a family of two pins, the
/// pins' and the via slots' (upper, lower) exchanged where it exchanges the
/// rows; the tracks' (left, right) exchanged where it exchanges the sides;
/// any other slot, a layer's or a node's, or a via slot of a family of one
/// pin, whose via slots are its stack's levels, or of none, itself.
pub fn slot_under<'f>(
    family: &'f ConstructionFamily,
    transform: Transform,
    slot: &'f str,
) -> &'f str {
    let slots = family.slots.as_option();
    let two_joins = slots.is_some_and(|s| s.pins.len() == 2);
    let swap = |list: &'f [String], on: bool| -> Option<&'f str> {
        if !on || list.len() != 2 {
            return None;
        }
        if list[0] == slot {
            Some(list[1].as_str())
        } else if list[1] == slot {
            Some(list[0].as_str())
        } else {
            None
        }
    };
    slots
        .and_then(|s| {
            let rows = two_joins && swaps_rows(transform);
            swap(&s.pins, rows)
                .or_else(|| swap(&s.vias, rows))
                .or_else(|| swap(&s.tracks, swaps_sides(transform)))
        })
        .unwrap_or(slot)
}

/// A reference of a construction under `transform`: a slot's (`$name`) by
/// `slot_under`, an item of its own by `nodes`, its map's pairs, where they
/// pair it, else unchanged (a segment's, which the caller maps by its ends).
fn reference_under(
    family: &ConstructionFamily,
    transform: Transform,
    nodes: &HashMap<&str, &str>,
    reference: &str,
) -> String {
    match reference.strip_prefix('$') {
        Some(slot) => format!("${}", slot_under(family, transform, slot)),
        None => nodes
            .get(reference)
            .map_or_else(|| reference.to_string(), |n| (*n).to_string()),
    }
}

/// What a construction's own ids name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Own {
    Via,
    Junction,
    Segment,
    Access,
    Group,
}

/// The ids of `alternative`'s own items, by kind; refused where one isn't
/// plain or comes twice.
fn own_ids<'a>(of: &str, alternative: &'a Construction) -> Result<HashMap<&'a str, Own>, String> {
    let mut ids: HashMap<&'a str, Own> = HashMap::new();
    let items = alternative
        .vias
        .iter()
        .map(|v| (v.id.as_str(), Own::Via))
        .chain(
            alternative
                .junctions
                .iter()
                .map(|j| (j.id.as_str(), Own::Junction)),
        )
        .chain(
            alternative
                .segments
                .iter()
                .map(|s| (s.id.as_str(), Own::Segment)),
        )
        .chain(
            alternative
                .accesses
                .iter()
                .map(|a| (a.id.as_str(), Own::Access)),
        )
        .chain(
            alternative
                .copper_groups
                .iter()
                .map(|g| (g.id.as_str(), Own::Group)),
        );
    for (id, kind) in items {
        if !plain(id) {
            return Err(format!(
                "{of}: an item's id {}, which is nonempty and without a '$'",
                quoted(id)
            ));
        }
        if ids.insert(id, kind).is_some() {
            return Err(format!("{of}: its id {} comes twice", quoted(id)));
        }
    }
    Ok(ids)
}

/// The slots of `family` by kind, each checked plain and unique.
struct SlotKinds<'a> {
    pins: HashSet<&'a str>,
    tracks: HashSet<&'a str>,
    layers: HashSet<&'a str>,
    vias: HashSet<&'a str>,
    nodes: HashSet<&'a str>,
    /// The track slots, left then right.
    track_ends: Vec<&'a str>,
}

fn slot_kinds(family: &ConstructionFamily) -> Result<SlotKinds<'_>, String> {
    let of = format!("family {}", quoted(&family.name));
    let Some(slots) = family.slots.as_option() else {
        return Err(format!("{of}: states no slots"));
    };
    let mut all: HashSet<&str> = HashSet::new();
    let mut kinds = SlotKinds {
        pins: HashSet::new(),
        tracks: HashSet::new(),
        layers: HashSet::new(),
        vias: HashSet::new(),
        nodes: HashSet::new(),
        track_ends: slots.tracks.iter().map(String::as_str).collect(),
    };
    for (list, set) in [
        (&slots.pins, &mut kinds.pins),
        (&slots.tracks, &mut kinds.tracks),
        (&slots.layers, &mut kinds.layers),
        (&slots.vias, &mut kinds.vias),
        (&slots.nodes, &mut kinds.nodes),
    ] {
        for slot in list {
            if !plain(slot) {
                return Err(format!(
                    "{of}: a slot {}, which is nonempty and without a '$'",
                    quoted(slot)
                ));
            }
            if !all.insert(slot.as_str()) {
                return Err(format!("{of}: the slot {} comes twice", quoted(slot)));
            }
            set.insert(slot.as_str());
        }
    }
    if kinds.pins.len() > 2 {
        return Err(format!(
            "{of}: {} pin slots, where a family joins two, upper then lower, or one, or lies \
             along a line and has none",
            kinds.pins.len()
        ));
    }
    if kinds.pins.is_empty() && kinds.nodes.is_empty() {
        return Err(format!(
            "{of}: neither pin nor node slots, where a family of no pins joins the nodes that \
             its writer binds"
        ));
    }
    if !(kinds.tracks.is_empty() || kinds.tracks.len() == 2) {
        return Err(format!(
            "{of}: {} track slots, where a track has two ends, left then right",
            kinds.tracks.len()
        ));
    }
    if !kinds.pins.is_empty() && !(kinds.vias.is_empty() || kinds.vias.len() == 2) {
        return Err(format!(
            "{of}: {} via slots, where a family's via slots are its two joins', upper then \
             lower, or its one join's stack's, lower then higher",
            kinds.vias.len()
        ));
    }
    Ok(kinds)
}

/// `family` refused where it is malformed: its name and slots, its
/// envelope, which a family of one or two pins states and one of none
/// doesn't, each alternative's items and what each names
/// (`alternative_checked`), a family of one pin's alternatives each leaving
/// its pin up or down (`pin_escape`), and its symmetries, one for each of
/// `TRANSFORMS`, each a bijection of its alternatives that maps each item
/// onto the image's item as the transform moves it, its own inverse
/// (`symmetry_checked`).
pub fn validate_family(family: &ConstructionFamily) -> Result<(), String> {
    if !plain(&family.name) {
        return Err(format!(
            "a family's name {}, which is nonempty and without a '$'",
            quoted(&family.name)
        ));
    }
    let of = format!("family {}", quoted(&family.name));
    let kinds = slot_kinds(family)?;
    if family.alternatives.is_empty() {
        return Err(format!("{of}: has no alternatives"));
    }
    let mut names: HashSet<&str> = HashSet::new();
    for alternative in &family.alternatives {
        if !plain(&alternative.name) {
            return Err(format!(
                "{of}: an alternative's name {}, which is nonempty and without a '$'",
                quoted(&alternative.name)
            ));
        }
        if !names.insert(alternative.name.as_str()) {
            return Err(format!(
                "{of}: its alternative {} comes twice",
                quoted(&alternative.name)
            ));
        }
        alternative_checked(family, &kinds, alternative)?;
        if kinds.pins.len() == 1
            && !matches!(
                pin_escape(family, alternative),
                Some(Direction::UP | Direction::DOWN)
            )
        {
            return Err(format!(
                "{of}: its alternative {} leaves its one pin by other than one segment up or \
                 down, which says the pin's side of the track",
                quoted(&alternative.name)
            ));
        }
    }
    if kinds.pins.is_empty() {
        if family.envelope.is_set() {
            return Err(format!(
                "{of}: states an envelope, where a family of no pins opens where its writer's \
                 rule finds it"
            ));
        }
    } else {
        envelope_checked(family, &kinds, &of)?;
    }
    let mut seen: Vec<Transform> = Vec::new();
    for symmetry in &family.symmetries {
        let Some(t) = symmetry
            .transform
            .as_known()
            .filter(|t| TRANSFORMS.contains(t))
        else {
            return Err(format!(
                "{of}: a symmetry's transform is one of MIRROR_X, MIRROR_Y and HALF_TURN"
            ));
        };
        if seen.contains(&t) {
            return Err(format!("{of}: its symmetry under {t:?} comes twice"));
        }
        seen.push(t);
    }
    for t in TRANSFORMS {
        if !seen.contains(&t) {
            return Err(format!("{of}: states no symmetry under {t:?}"));
        }
    }
    for symmetry in &family.symmetries {
        symmetry_checked(family, symmetry)?;
    }
    Ok(())
}

/// The envelope of `family`, of one or two pins (`kinds`), refused where it
/// is unset, its axis isn't X or Y, its multiple is under 1, or its fallback
/// is no alternative of the family's, one that requires an intent, or, of a
/// family of one pin, one that leaves its pin otherwise than down
/// (`pin_escape`).
fn envelope_checked(
    family: &ConstructionFamily,
    kinds: &SlotKinds<'_>,
    of: &str,
) -> Result<(), String> {
    let Some(envelope) = family.envelope.as_option() else {
        return Err(format!("{of}: states no envelope"));
    };
    if !matches!(envelope.axis.as_known(), Some(Axis::X | Axis::Y)) {
        return Err(format!("{of}: its envelope's axis is X or Y"));
    }
    if envelope.pitch_multiple < 1 {
        return Err(format!(
            "{of}: its envelope's pitch multiple {}, which is at least 1",
            envelope.pitch_multiple
        ));
    }
    match family
        .alternatives
        .iter()
        .find(|a| a.name == envelope.fallback_alternative)
    {
        None => Err(format!(
            "{of}: its envelope's fallback {} is no alternative of the family's",
            quoted(&envelope.fallback_alternative)
        )),
        Some(fallback) if !fallback.requires_intent.is_empty() => Err(format!(
            "{of}: its envelope's fallback {} requires an intent, where a fallback takes every \
             placement",
            quoted(&fallback.name)
        )),
        Some(fallback)
            if kinds.pins.len() == 1 && pin_escape(family, fallback) != Some(Direction::DOWN) =>
        {
            Err(format!(
                "{of}: its envelope's fallback {} leaves its pin otherwise than down, where a \
                 one-join family's fallback is its pin's above the track",
                quoted(&fallback.name)
            ))
        }
        Some(_) => Ok(()),
    }
}

/// `alternative` of `family` refused where its tier is negative, an intent
/// unknown or repeated, an id not plain or repeated, or an item names what
/// it may not: a layer a layer slot, a landing two track slots and the
/// via's bottom or top, a via's place a pin or node slot, never with a
/// landing, a segment's end a pin, track or node slot or a node of its own,
/// its overhang a node's end, an access a pin slot's escape to a via of its
/// own, a copper group its own segments and vias on its layer, its covers'
/// owners its own nodes and their edges its members' fitting sides, and a
/// binding a via slot once to a via of its own; or where a junction ends
/// fewer than two segments, a via none, or its segments and landings leave
/// apart what they join (`joined`).
fn alternative_checked(
    family: &ConstructionFamily,
    kinds: &SlotKinds<'_>,
    alternative: &Construction,
) -> Result<(), String> {
    let of = format!(
        "family {}'s alternative {}",
        quoted(&family.name),
        quoted(&alternative.name)
    );
    if alternative.preference_tier < 0 {
        return Err(format!(
            "{of}: a preference tier of {}, which is at least 0",
            alternative.preference_tier
        ));
    }
    let mut intents = Vec::new();
    for intent in &alternative.requires_intent {
        match intent.as_known() {
            Some(Intent::INTENT_UNSPECIFIED) | None => {
                return Err(format!("{of}: requires an unspecified or unknown intent"));
            }
            Some(i) if intents.contains(&i) => {
                return Err(format!("{of}: requires {i:?} twice"));
            }
            Some(i) => intents.push(i),
        }
    }
    let ids = own_ids(&of, alternative)?;
    let slot = |reference: &str, set: &HashSet<&str>| -> bool {
        reference.strip_prefix('$').is_some_and(|s| set.contains(s))
    };
    let layer = |what: &str, reference: &str| -> Result<(), String> {
        if slot(reference, &kinds.layers) {
            Ok(())
        } else {
            Err(format!(
                "{of}: {what} is on {}, which is no layer slot of the family's",
                quoted(reference)
            ))
        }
    };
    let node =
        |reference: &str| -> bool { matches!(ids.get(reference), Some(Own::Via | Own::Junction)) };
    let mut vias: HashMap<&str, (&str, &str)> = HashMap::new();
    for via in &alternative.vias {
        let what = format!("the via {}", quoted(&via.id));
        layer(&what, &via.bottom)?;
        layer(&what, &via.top)?;
        if via.bottom == via.top {
            return Err(format!("{of}: {what} joins {} to itself", quoted(&via.top)));
        }
        if let Some(on) = via.on.as_option() {
            if !slot(&on.first, &kinds.tracks)
                || !slot(&on.second, &kinds.tracks)
                || on.first == on.second
            {
                return Err(format!(
                    "{of}: {what} lands between {} and {}, where it lands between the family's \
                     two track slots",
                    quoted(&on.first),
                    quoted(&on.second)
                ));
            }
            if on.layer != via.bottom && on.layer != via.top {
                return Err(format!(
                    "{of}: {what} lands on a track of {}, which is neither its bottom nor its top",
                    quoted(&on.layer)
                ));
            }
            if !via.at.is_empty() {
                return Err(format!(
                    "{of}: {what} both lands on a track and stands at {}, where a via does one",
                    quoted(&via.at)
                ));
            }
        }
        if !via.at.is_empty() && !(slot(&via.at, &kinds.pins) || slot(&via.at, &kinds.nodes)) {
            return Err(format!(
                "{of}: {what} stands at {}, which is neither a pin slot nor a node slot",
                quoted(&via.at)
            ));
        }
        vias.insert(via.id.as_str(), (via.bottom.as_str(), via.top.as_str()));
    }
    let mut junctions: HashMap<&str, &str> = HashMap::new();
    for junction in &alternative.junctions {
        layer(
            &format!("the junction {}", quoted(&junction.id)),
            &junction.layer,
        )?;
        junctions.insert(junction.id.as_str(), junction.layer.as_str());
    }
    let mut ends: HashMap<&str, usize> = HashMap::new();
    let mut segments: HashMap<&str, &ConstructionSegment> = HashMap::new();
    for s in &alternative.segments {
        let what = format!("the segment {}", quoted(&s.id));
        layer(&what, &s.layer)?;
        for end in [&s.start, &s.end] {
            let slotted =
                slot(end, &kinds.pins) || slot(end, &kinds.tracks) || slot(end, &kinds.nodes);
            if !(slotted || node(end)) {
                return Err(format!(
                    "{of}: {what} ends at {}, which is neither a pin, track or node slot nor a \
                     node of its own",
                    quoted(end)
                ));
            }
            if let Some((bottom, top)) = vias.get(end.as_str())
                && *bottom != s.layer
                && *top != s.layer
            {
                return Err(format!(
                    "{of}: {what} on {} ends at the via {}, which doesn't reach its layer",
                    quoted(&s.layer),
                    quoted(end)
                ));
            }
            if let Some(j_layer) = junctions.get(end.as_str())
                && *j_layer != s.layer
            {
                return Err(format!(
                    "{of}: {what} on {} ends at the junction {}, which is on {}",
                    quoted(&s.layer),
                    quoted(end),
                    quoted(j_layer)
                ));
            }
            *ends.entry(end.as_str()).or_default() += 1;
        }
        if s.start == s.end {
            return Err(format!("{of}: {what} starts and ends at one node"));
        }
        if !matches!(
            s.direction.as_known(),
            Some(Direction::RIGHT | Direction::LEFT | Direction::UP | Direction::DOWN)
        ) {
            return Err(format!("{of}: {what}'s direction is unset or unknown"));
        }
        for (overhang, end) in [(s.start_overhang, &s.start), (s.end_overhang, &s.end)] {
            if overhang && !node(end) {
                return Err(format!(
                    "{of}: {what} may stand past {}, which is no node of its own: a free end \
                     is a construction's own",
                    quoted(end)
                ));
            }
        }
        segments.insert(s.id.as_str(), s);
    }
    for junction in &alternative.junctions {
        if ends.get(junction.id.as_str()).copied().unwrap_or(0) < 2 {
            return Err(format!(
                "{of}: the junction {} ends fewer than two segments",
                quoted(&junction.id)
            ));
        }
    }
    for via in &alternative.vias {
        if !ends.contains_key(via.id.as_str()) {
            return Err(format!("{of}: the via {} ends no segment", quoted(&via.id)));
        }
    }
    let mut accessed: HashSet<&str> = HashSet::new();
    for a in &alternative.accesses {
        let what = format!("the access {}", quoted(&a.id));
        if !slot(&a.pin, &kinds.pins) {
            return Err(format!(
                "{of}: {what} is of {}, which is no pin slot of the family's",
                quoted(&a.pin)
            ));
        }
        if !accessed.insert(a.pin.as_str()) {
            return Err(format!("{of}: {} has two accesses", quoted(&a.pin)));
        }
        if !vias.contains_key(a.landing.as_str()) {
            return Err(format!(
                "{of}: {what} lands on {}, which is no via of its own",
                quoted(&a.landing)
            ));
        }
        let escape = alternative.segments.iter().find(|s| {
            (s.start == a.pin && s.end == a.landing) || (s.end == a.pin && s.start == a.landing)
        });
        let Some(escape) = escape else {
            return Err(format!(
                "{of}: {what} has no escape from {} to {}, which an access accompanies",
                quoted(&a.pin),
                quoted(&a.landing)
            ));
        };
        let leaves = if escape.start == a.pin {
            escape.direction.as_known()
        } else {
            escape.direction.as_known().map(reversed)
        };
        let side = match a.side.as_known() {
            Some(AccessSide::UP) => Direction::UP,
            Some(AccessSide::DOWN) => Direction::DOWN,
            _ => return Err(format!("{of}: {what}'s side is unset or unknown")),
        };
        if leaves != Some(side) {
            return Err(format!(
                "{of}: {what} leaves its pin {side:?}, where its escape {} leaves it {leaves:?}",
                quoted(&escape.id)
            ));
        }
    }
    for g in &alternative.copper_groups {
        let what = format!("the copper group {}", quoted(&g.id));
        layer(&what, &g.layer)?;
        if g.members.len() < 2 {
            return Err(format!("{of}: {what} has fewer than two members"));
        }
        let mut members: HashSet<&str> = HashSet::new();
        for m in &g.members {
            let on = match ids.get(m.as_str()) {
                Some(Own::Segment) => segments[m.as_str()].layer == g.layer,
                Some(Own::Via) => {
                    let (bottom, top) = vias[m.as_str()];
                    bottom == g.layer || top == g.layer
                }
                _ => {
                    return Err(format!(
                        "{of}: {what}'s member {} is no segment or via of its own",
                        quoted(m)
                    ));
                }
            };
            if !on {
                return Err(format!(
                    "{of}: {what}'s member {} has no shape on {}",
                    quoted(m),
                    quoted(&g.layer)
                ));
            }
            if !members.insert(m.as_str()) {
                return Err(format!("{of}: {what}'s member {} comes twice", quoted(m)));
            }
        }
        for w in &g.area_waived {
            if !members.contains(w.as_str()) || ids.get(w.as_str()) != Some(&Own::Segment) {
                return Err(format!(
                    "{of}: {what} waives the area of {}, which is no segment among its members",
                    quoted(w)
                ));
            }
        }
        for c in &g.covers {
            if !node(&c.owner) {
                return Err(format!(
                    "{of}: {what}'s cover is owned by {}, which is no node of its own",
                    quoted(&c.owner)
                ));
            }
            for (edge, sides) in [
                (&c.left, [Edge::LEFT, Edge::RIGHT]),
                (&c.right, [Edge::LEFT, Edge::RIGHT]),
                (&c.bottom, [Edge::BOTTOM, Edge::TOP]),
                (&c.top, [Edge::BOTTOM, Edge::TOP]),
            ] {
                let Some(e) = edge.as_option() else {
                    return Err(format!("{of}: {what}'s cover leaves an edge unset"));
                };
                if !members.contains(e.member.as_str()) {
                    return Err(format!(
                        "{of}: {what}'s cover edge names {}, which is none of its members",
                        quoted(&e.member)
                    ));
                }
                if !e.side.as_known().is_some_and(|s| sides.contains(&s)) {
                    return Err(format!(
                        "{of}: {what}'s cover edge of {} takes a side across its own",
                        quoted(&e.member)
                    ));
                }
            }
        }
    }
    let mut bound: HashSet<&str> = HashSet::new();
    for b in &alternative.bindings {
        if !kinds.vias.contains(b.slot.as_str()) {
            return Err(format!(
                "{of}: binds {}, which is no via slot of the family's",
                quoted(&b.slot)
            ));
        }
        if !bound.insert(b.slot.as_str()) {
            return Err(format!("{of}: binds {} twice", quoted(&b.slot)));
        }
        if !vias.contains_key(b.node.as_str()) {
            return Err(format!(
                "{of}: binds {} to {}, which is no via of its own",
                quoted(&b.slot),
                quoted(&b.node)
            ));
        }
    }
    joined(&of, kinds, alternative)
}

/// `alternative` refused where its segments, its vias' landings and their
/// places leave apart what it joins: of a family of two pins, the pins and
/// its track, where it has one, any landing on the track or segment ending
/// at one of its slots joined to it; of a family of no pins, its track's two
/// ends, a landing joining both, and each node slot that it names with
/// another slot; and of either, each node of its own with a slot.
fn joined(of: &str, kinds: &SlotKinds<'_>, alternative: &Construction) -> Result<(), String> {
    const TRACK: &str = "$track";
    let mut parent: HashMap<String, String> = HashMap::new();
    fn root(parent: &mut HashMap<String, String>, x: &str) -> String {
        let mut at = x.to_string();
        while let Some(p) = parent.get(&at).filter(|p| **p != at) {
            at = p.clone();
        }
        at
    }
    let mut join = |a: &str, b: &str| {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        if ra != rb {
            parent.insert(ra, rb);
        }
    };
    let pinned = !kinds.pins.is_empty();
    let ends: Vec<String> = kinds.track_ends.iter().map(|t| format!("${t}")).collect();
    // A family of two pins' track is one place whatever its ends; a family
    // of none's track is its two ends, which a landing joins.
    if pinned {
        for end in &ends {
            join(end, TRACK);
        }
    }
    for s in &alternative.segments {
        join(&s.start, &s.end);
    }
    for v in &alternative.vias {
        if v.on.is_set() {
            if pinned {
                join(&v.id, TRACK);
            } else {
                for end in &ends {
                    join(&v.id, end);
                }
            }
        }
        if !v.at.is_empty() {
            join(&v.id, &v.at);
        }
    }
    let apart = |a: &str, b: &str| {
        format!(
            "{of}: its segments and landings leave {} apart from {}",
            quoted(a),
            quoted(b)
        )
    };
    if pinned {
        let mut wanted: Vec<String> = kinds.pins.iter().map(|p| format!("${p}")).collect();
        if !kinds.tracks.is_empty() {
            wanted.push(TRACK.to_string());
        }
        wanted.sort();
        let first = root(&mut parent, &wanted[0]);
        for w in &wanted[1..] {
            if root(&mut parent, w) != first {
                return Err(apart(w, &wanted[0]));
            }
        }
    } else {
        if let [left, right] = &ends[..]
            && root(&mut parent, left) != root(&mut parent, right)
        {
            return Err(apart(right, left));
        }
        let named: BTreeSet<&str> = alternative
            .segments
            .iter()
            .flat_map(|s| [s.start.as_str(), s.end.as_str()])
            .chain(alternative.vias.iter().map(|v| v.at.as_str()))
            .filter(|r| {
                r.strip_prefix('$')
                    .is_some_and(|slot| kinds.nodes.contains(slot))
            })
            .collect();
        let slots: Vec<String> = kinds
            .nodes
            .iter()
            .chain(&kinds.track_ends)
            .chain(&kinds.pins)
            .map(|s| format!("${s}"))
            .collect();
        for n in named {
            let here = root(&mut parent, n);
            let other = slots
                .iter()
                .filter(|s| s.as_str() != n)
                .any(|s| root(&mut parent, s) == here);
            if !other {
                return Err(format!(
                    "{of}: its segments and landings join {} to no other slot",
                    quoted(n)
                ));
            }
        }
    }
    let slots: Vec<String> = kinds
        .pins
        .iter()
        .chain(&kinds.track_ends)
        .chain(&kinds.nodes)
        .map(|s| format!("${s}"))
        .chain(pinned.then(|| TRACK.to_string()))
        .collect();
    let roots: HashSet<String> = slots.iter().map(|s| root(&mut parent, s)).collect();
    for id in alternative
        .vias
        .iter()
        .map(|v| v.id.as_str())
        .chain(alternative.junctions.iter().map(|j| j.id.as_str()))
    {
        if !roots.contains(&root(&mut parent, id)) {
            return Err(format!(
                "{of}: its segments and landings join its node {} to no slot",
                quoted(id)
            ));
        }
    }
    Ok(())
}

/// The alternative of `family` named `name`.
fn alternative<'f>(family: &'f ConstructionFamily, name: &str) -> Option<&'f Construction> {
    family.alternatives.iter().find(|a| a.name == name)
}

/// `symmetry` of `family` refused where it isn't a bijection of the
/// family's alternatives onto themselves, its own inverse, that keeps each
/// alternative's tier, maps its intents as the transform maps the rows
/// (`intent_under`), pairs its nodes one to one with the image's of their
/// kind and layers, and maps each of its items onto the image's as the
/// transform moves it: each segment onto one between the images of its
/// ends on its layer, its direction as `direction_under` turns it, as it
/// continues a rail or doesn't; each via's landing onto the image's tracks
/// and its place onto the image's; each access onto the image pin's
/// onto the image's landing; each binding onto the image slot's; each
/// copper group onto one of the images of its members, waived and covered
/// alike, each cover's edges on the sides that `edge_under` gives.
fn symmetry_checked(
    family: &ConstructionFamily,
    symmetry: &ConstructionSymmetry,
) -> Result<(), String> {
    let t = symmetry.transform.as_known().expect("a transform, checked");
    let of = format!("family {}'s symmetry under {t:?}", quoted(&family.name));
    let mut from: HashSet<&str> = HashSet::new();
    let mut onto: HashSet<&str> = HashSet::new();
    for map in &symmetry.maps {
        if alternative(family, &map.from).is_none() || alternative(family, &map.to).is_none() {
            return Err(format!(
                "{of}: maps {} onto {}, where each is an alternative of the family's",
                quoted(&map.from),
                quoted(&map.to)
            ));
        }
        if !from.insert(map.from.as_str()) || !onto.insert(map.to.as_str()) {
            return Err(format!(
                "{of}: maps {} onto {}, where each alternative maps once onto a distinct one",
                quoted(&map.from),
                quoted(&map.to)
            ));
        }
    }
    if from.len() != family.alternatives.len() || onto.len() != family.alternatives.len() {
        return Err(format!(
            "{of}: maps {} of the family's {} alternatives onto {}, where it maps each onto one",
            from.len(),
            family.alternatives.len(),
            onto.len()
        ));
    }
    for map in &symmetry.maps {
        image_checked(family, symmetry, t, map, &of)?;
    }
    Ok(())
}

/// `map` of `symmetry` refused as `symmetry_checked` says.
fn image_checked(
    family: &ConstructionFamily,
    symmetry: &ConstructionSymmetry,
    t: Transform,
    map: &ConstructionImage,
    of: &str,
) -> Result<(), String> {
    let a = alternative(family, &map.from).expect("checked");
    let b = alternative(family, &map.to).expect("checked");
    let at = format!("{of}: {} onto {}", quoted(&a.name), quoted(&b.name));
    let back = symmetry
        .maps
        .iter()
        .find(|m| m.from == map.to)
        .expect("a bijection, checked");
    if back.to != map.from {
        return Err(format!(
            "{at}: maps {} back onto {}, where the transform is its own inverse",
            quoted(&back.from),
            quoted(&back.to)
        ));
    }
    if a.preference_tier != b.preference_tier {
        return Err(format!(
            "{at}: their tiers {} and {} differ",
            a.preference_tier, b.preference_tier
        ));
    }
    let intents = |c: &Construction, under: bool| -> BTreeSet<i32> {
        c.requires_intent
            .iter()
            .filter_map(EnumValue::as_known)
            .map(|i| {
                let i = if under { intent_under(t, i) } else { i };
                i as i32
            })
            .collect()
    };
    if intents(a, true) != intents(b, false) {
        return Err(format!(
            "{at}: requires intents that the transform doesn't map onto the image's"
        ));
    }
    // The nodes' pairs, one to one, of a kind and layers.
    fn nodes_of(c: &Construction) -> HashMap<&str, (bool, String, String)> {
        c.vias
            .iter()
            .map(|v| (v.id.as_str(), (true, v.bottom.clone(), v.top.clone())))
            .chain(
                c.junctions
                    .iter()
                    .map(|j| (j.id.as_str(), (false, j.layer.clone(), String::new()))),
            )
            .collect()
    }
    let (na, nb) = (nodes_of(a), nodes_of(b));
    let mut pairs: HashMap<&str, &str> = HashMap::new();
    let mut images: HashSet<&str> = HashSet::new();
    for p in &map.nodes {
        let (Some(x), Some(y)) = (na.get(p.first.as_str()), nb.get(p.second.as_str())) else {
            return Err(format!(
                "{at}: pairs {} with {}, where a pair is of a node of each",
                quoted(&p.first),
                quoted(&p.second)
            ));
        };
        if x != y {
            return Err(format!(
                "{at}: pairs {} with {}, nodes of different kinds or layers",
                quoted(&p.first),
                quoted(&p.second)
            ));
        }
        if pairs.insert(p.first.as_str(), p.second.as_str()).is_some()
            || !images.insert(p.second.as_str())
        {
            return Err(format!(
                "{at}: pairs {} or {} twice",
                quoted(&p.first),
                quoted(&p.second)
            ));
        }
    }
    if pairs.len() != na.len() || images.len() != nb.len() {
        return Err(format!(
            "{at}: pairs {} of {} nodes with {} of {}, where it pairs every node",
            pairs.len(),
            na.len(),
            images.len(),
            nb.len()
        ));
    }
    let back_pairs: HashMap<&str, &str> = back
        .nodes
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    for (x, y) in &pairs {
        if back_pairs.get(y) != Some(x) {
            return Err(format!(
                "{at}: pairs {} with {}, which the map back doesn't pair back",
                quoted(x),
                quoted(y)
            ));
        }
    }
    let under = |reference: &str| reference_under(family, t, &pairs, reference);
    // Each segment onto one between its ends' images, turned.
    let mut segment_images: HashMap<&str, &str> = HashMap::new();
    for s in &a.segments {
        let (start, end) = (under(&s.start), under(&s.end));
        let d = direction_under(t, s.direction.as_known().expect("checked"));
        let found = b.segments.iter().find(|x| {
            x.layer == under(&s.layer)
                && x.continues == s.continues
                && ((x.start == start
                    && x.end == end
                    && x.direction.as_known() == Some(d)
                    && x.start_overhang == s.start_overhang
                    && x.end_overhang == s.end_overhang)
                    || (x.start == end
                        && x.end == start
                        && x.direction.as_known() == Some(reversed(d))
                        && x.start_overhang == s.end_overhang
                        && x.end_overhang == s.start_overhang))
        });
        let Some(found) = found else {
            return Err(format!(
                "{at}: its segment {} has no image from {} to {} going {d:?}",
                quoted(&s.id),
                quoted(&start),
                quoted(&end)
            ));
        };
        segment_images.insert(s.id.as_str(), found.id.as_str());
    }
    if segment_images.len() != b.segments.len()
        || segment_images.values().collect::<HashSet<_>>().len() != b.segments.len()
    {
        return Err(format!(
            "{at}: maps its {} segments onto {} of the image's {}",
            a.segments.len(),
            segment_images.values().collect::<HashSet<_>>().len(),
            b.segments.len()
        ));
    }
    let item = |id: &str| -> String {
        segment_images
            .get(id)
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| under(id))
    };
    // Each via's landing onto the image's tracks.
    for v in &a.vias {
        let image = b
            .vias
            .iter()
            .find(|x| x.id == under(&v.id))
            .expect("a paired via");
        let landing =
            |l: Option<&constructions_rust_proto::ledare::routing::ConstructionLanding>,
             mapped: bool| {
                l.map(|l| {
                    let f = |r: &str| if mapped { under(r) } else { r.to_string() };
                    let mut ends = [f(&l.first), f(&l.second)];
                    ends.sort();
                    (ends, f(&l.layer))
                })
            };
        if landing(v.on.as_option(), true) != landing(image.on.as_option(), false) {
            return Err(format!(
                "{at}: its via {}'s landing isn't its image's",
                quoted(&v.id)
            ));
        }
        let place = if v.at.is_empty() {
            String::new()
        } else {
            under(&v.at)
        };
        if place != image.at {
            return Err(format!(
                "{at}: its via {}'s place isn't its image's",
                quoted(&v.id)
            ));
        }
    }
    // Each access onto the image pin's, landing on the landing's image.
    let accesses = |c: &Construction, mapped: bool| -> BTreeSet<(String, String, i32)> {
        c.accesses
            .iter()
            .map(|x| {
                let f = |r: &str| if mapped { under(r) } else { r.to_string() };
                let side = x.side.as_known().expect("checked");
                let side = if mapped && swaps_rows(t) {
                    match side {
                        AccessSide::UP => AccessSide::DOWN,
                        AccessSide::DOWN => AccessSide::UP,
                        other => other,
                    }
                } else {
                    side
                };
                (f(&x.pin), f(&x.landing), side as i32)
            })
            .collect()
    };
    if accesses(a, true) != accesses(b, false) {
        return Err(format!("{at}: its accesses aren't the image's"));
    }
    // Each binding onto the image slot's.
    let bindings = |c: &Construction, mapped: bool| -> BTreeSet<(String, String)> {
        c.bindings
            .iter()
            .map(|x| {
                if mapped {
                    (slot_under(family, t, &x.slot).to_string(), under(&x.node))
                } else {
                    (x.slot.clone(), x.node.clone())
                }
            })
            .collect()
    };
    if bindings(a, true) != bindings(b, false) {
        return Err(format!("{at}: its bindings aren't the image's"));
    }
    // Each copper group onto one of its members' images, covers turned.
    type Cover = (String, [(String, i32); 4]);
    let groups = |c: &Construction,
                  mapped: bool|
     -> BTreeSet<(BTreeSet<String>, BTreeSet<String>, BTreeSet<Cover>)> {
        let f = |r: &str| if mapped { item(r) } else { r.to_string() };
        c.copper_groups
            .iter()
            .map(|g| {
                let covers = g
                    .covers
                    .iter()
                    .map(|cover| {
                        let edge = |e: Option<&CoverEdge>| {
                            let e = e.expect("checked");
                            let side = e.side.as_known().expect("checked");
                            let side = if mapped { edge_under(t, side) } else { side };
                            (f(&e.member), side as i32)
                        };
                        // Under a transform the left edge is the image's
                        // right where it swaps the sides, and so on.
                        let (mut l, mut b, mut r, mut tp) = (
                            edge(cover.left.as_option()),
                            edge(cover.bottom.as_option()),
                            edge(cover.right.as_option()),
                            edge(cover.top.as_option()),
                        );
                        if mapped && swaps_sides(t) {
                            std::mem::swap(&mut l, &mut r);
                        }
                        if mapped && swaps_rows(t) {
                            std::mem::swap(&mut b, &mut tp);
                        }
                        (f(&cover.owner), [l, b, r, tp])
                    })
                    .collect();
                (
                    g.members.iter().map(|m| f(m)).collect(),
                    g.area_waived.iter().map(|m| f(m)).collect(),
                    covers,
                )
            })
            .collect()
    };
    if groups(a, true) != groups(b, false) {
        return Err(format!("{at}: its copper groups aren't the image's"));
    }
    Ok(())
}

/// The alternative that `family` maps `name` onto under `transform`.
pub fn mapped<'f>(
    family: &'f ConstructionFamily,
    transform: Transform,
    name: &str,
) -> Result<&'f ConstructionImage, String> {
    family
        .symmetries
        .iter()
        .find(|s| s.transform.as_known() == Some(transform))
        .and_then(|s| s.maps.iter().find(|m| m.from == name))
        .ok_or_else(|| {
            format!(
                "family {} maps no {} under {transform:?}",
                quoted(&family.name),
                quoted(name)
            )
        })
}

/// The coarse envelope of `family` for an escape layer of pitch `pitch_nm`:
/// its pitch multiple of it, in nm.
pub fn envelope_nm(family: &ConstructionFamily, pitch_nm: i64) -> i64 {
    let multiple = family.envelope.as_option().map_or(0, |e| e.pitch_multiple);
    i64::from(multiple) * pitch_nm
}

/// Whether two joins `apart_nm` apart along the envelope's axis open a site
/// of `family` for an escape layer of pitch `pitch_nm`.
pub fn opens(family: &ConstructionFamily, pitch_nm: i64, apart_nm: i64) -> bool {
    apart_nm.abs() <= envelope_nm(family, pitch_nm)
}

/// The access that a writer gives a pin of a site: its envelope, the
/// graph's vias on the collector track, and, where `own_vias` is set, the
/// alternative's own vias that share its access landing's horizontal line
/// (and `envelope` itself only where that landing sits on the track, as
/// `graph_rows` requires every envelope via to share the landing's y).
#[derive(Clone, Debug, Default)]
pub struct Access {
    pub envelope: Vec<String>,
    pub own_vias: bool,
}

/// What a writer binds to instantiate a family as a site: the site's name,
/// its net, the graph's name of each pin, track, node and layer slot, the
/// pins' accesses (none: the alternatives take no access), the width of
/// each layer slot's segments (none: the layer's least), the intents that
/// the design allows, what the statements ask of the via slots: that some
/// statement names one (`vias_named`), which leaves out an alternative that
/// binds none, and that the two slots' statements conflict
/// (`vias_distinct`), which leaves out one that binds both to one via. Of a
/// family of one join, whether its pin stands below its track
/// (`pin_below`), which leaves out the alternatives of a pin above it, and
/// else those of a pin below it (`pin_escape`). The alternatives that the
/// placement leaves out (`left_out`), which the catalogue's symbols can't
/// say, as on which side of a rail's end a column stands, or which of two
/// layers is the lower; and the nodes of node slots that are the
/// alternatives' own (`own_nodes`), each in every alternative that names its
/// slot and none else, as a rail's end's pin, which only the metal taken on
/// from it lands on, by the slot.
#[derive(Clone, Debug, Default)]
pub struct Bindings {
    pub site: String,
    pub net: String,
    pub slots: BTreeMap<String, String>,
    pub accesses: BTreeMap<String, Access>,
    pub widths: BTreeMap<String, i64>,
    pub allowed: Vec<Intent>,
    pub vias_named: bool,
    pub vias_distinct: bool,
    pub pin_below: bool,
    pub left_out: BTreeSet<String>,
    pub own_nodes: BTreeMap<String, graph::Node>,
}

impl Bindings {
    /// Bindings of `site` of `net` with every intent allowed and nothing
    /// asked of the vias, its slots as given.
    pub fn new(site: &str, net: &str, slots: &[(&str, &str)]) -> Bindings {
        Bindings {
            site: site.into(),
            net: net.into(),
            slots: slots
                .iter()
                .map(|(s, g)| ((*s).to_string(), (*g).to_string()))
                .collect(),
            accesses: BTreeMap::new(),
            widths: BTreeMap::new(),
            allowed: vec![
                Intent::SHARED_VIA_ALLOWED,
                Intent::REACH_FROM_UPPER_ALLOWED,
                Intent::REACH_FROM_LOWER_ALLOWED,
                Intent::STEP_ALLOWED,
            ],
            vias_named: false,
            vias_distinct: false,
            pin_below: false,
            left_out: BTreeSet::new(),
            own_nodes: BTreeMap::new(),
        }
    }
}

/// The graph's name of the item `id` of `alternative` of the site `site`.
pub fn item_name(site: &str, alternative: &str, id: &str) -> String {
    format!("{site}.{alternative}.{id}")
}

/// The graph's name of the slot `slot` of the site `site`.
pub fn slot_name(site: &str, slot: &str) -> String {
    format!("{site}.{slot}")
}

/// Whether `bindings` offer `alternative`: not left out, the intents that it
/// requires allowed, a via slot bound where a statement names one, two
/// distinct vias where the slots' statements conflict, and of a family of
/// one join, its pin on the side of the track that `bindings` say.
pub fn offered(
    family: &ConstructionFamily,
    alternative: &Construction,
    bindings: &Bindings,
) -> bool {
    if bindings.left_out.contains(&alternative.name) {
        return false;
    }
    let intents = alternative
        .requires_intent
        .iter()
        .filter_map(EnumValue::as_known)
        .all(|i| bindings.allowed.contains(&i));
    let vias = family.slots.as_option().map_or(0, |s| s.vias.len());
    let named = !bindings.vias_named || (vias > 0 && alternative.bindings.len() == vias);
    let distinct = !bindings.vias_distinct
        || alternative
            .bindings
            .iter()
            .map(|b| b.node.as_str())
            .collect::<HashSet<_>>()
            .len()
            == alternative.bindings.len();
    let side = match pin_escape(family, alternative) {
        Some(d) => (d == Direction::UP) == bindings.pin_below,
        None => true,
    };
    intents && named && distinct && side
}

/// A construction's items as the graph names them: `name` of each of its
/// own ids, and each slot reference's binding.
struct Namer<'a> {
    bindings: &'a Bindings,
    name: &'a dyn Fn(&str) -> String,
}

impl Namer<'_> {
    fn of(&self, reference: &str) -> Result<String, String> {
        match reference.strip_prefix('$') {
            Some(slot) => self.bindings.slots.get(slot).cloned().ok_or_else(|| {
                format!(
                    "site {}: binds no {}",
                    quoted(&self.bindings.site),
                    quoted(slot)
                )
            }),
            None => Ok((self.name)(reference)),
        }
    }
}

/// The graph's items of one construction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Items {
    pub nodes: Vec<graph::Node>,
    pub segments: Vec<graph::Segment>,
    pub accesses: Vec<graph::NativeAccess>,
    pub copper_groups: Vec<graph::CopperGroup>,
}

/// `alternative`'s items as `namer` names them, with the accesses of the
/// pins that `bindings` gives one, the widths that it gives the segments'
/// layer slots, and first the nodes that it gives as the alternative's own
/// of the node slots that the alternative names.
fn items(
    alternative: &Construction,
    bindings: &Bindings,
    namer: &Namer<'_>,
) -> Result<Items, String> {
    let mut found = Items::default();
    let named: BTreeSet<&str> = alternative
        .segments
        .iter()
        .flat_map(|s| [s.start.as_str(), s.end.as_str()])
        .chain(alternative.vias.iter().map(|v| v.at.as_str()))
        .filter_map(|r| r.strip_prefix('$'))
        .collect();
    for (slot, node) in &bindings.own_nodes {
        if named.contains(slot.as_str()) {
            found.nodes.push(node.clone());
        }
    }
    let mut own_vias: Vec<(&str, String)> = Vec::new();
    for v in &alternative.vias {
        let on = match v.on.as_option() {
            Some(on) => MessageField::some(graph::Landing {
                first: namer.of(&on.first)?,
                second: namer.of(&on.second)?,
                layer: namer.of(&on.layer)?,
                ..Default::default()
            }),
            None => MessageField::none(),
        };
        let name = namer.of(&v.id)?;
        own_vias.push((v.id.as_str(), name.clone()));
        let at = if v.at.is_empty() {
            None
        } else {
            Some(namer.of(&v.at)?)
        };
        found.nodes.push(graph::Node {
            kind: Some(Kind::Via(Box::new(graph::Via {
                name,
                bottom: namer.of(&v.bottom)?,
                top: namer.of(&v.top)?,
                at,
                on,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for j in &alternative.junctions {
        found.nodes.push(graph::Node {
            kind: Some(Kind::Junction(Box::new(graph::Junction {
                name: namer.of(&j.id)?,
                layer: namer.of(&j.layer)?,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for s in &alternative.segments {
        found.segments.push(graph::Segment {
            name: namer.of(&s.id)?,
            layer: namer.of(&s.layer)?,
            start: namer.of(&s.start)?,
            end: namer.of(&s.end)?,
            direction: s.direction,
            width: s
                .layer
                .strip_prefix('$')
                .and_then(|slot| bindings.widths.get(slot))
                .copied()
                .unwrap_or(0),
            continues: s.continues,
            start_overhang: s.start_overhang,
            end_overhang: s.end_overhang,
            ..Default::default()
        });
    }
    // Vias that share a given access landing's horizontal line (connected
    // through horizontal segments or landed on the same track), and whether
    // that line is a collector track (contains a track-landed via). Lifted
    // landings off the track must not include collector-track vias in their
    // envelope (`graph_rows` requires every envelope via to share `landing.y`).
    let same_y_vias = |landing: &str| -> (bool, Vec<String>) {
        let mut same: BTreeSet<&str> = BTreeSet::from([landing]);
        fn track_of(v: &ConstructionVia) -> Option<([&str; 2], &str)> {
            let on = v.on.as_option()?;
            let mut ends = [on.first.as_str(), on.second.as_str()];
            ends.sort();
            Some((ends, on.layer.as_str()))
        }
        let mut changed = true;
        while changed {
            changed = false;
            for s in &alternative.segments {
                let horiz = matches!(
                    s.direction.as_known(),
                    Some(Direction::LEFT | Direction::RIGHT)
                );
                if horiz {
                    if same.contains(s.start.as_str()) {
                        changed |= same.insert(s.end.as_str());
                    }
                    if same.contains(s.end.as_str()) {
                        changed |= same.insert(s.start.as_str());
                    }
                }
            }
            let tracks: Vec<([&str; 2], &str)> = alternative
                .vias
                .iter()
                .filter(|v| same.contains(v.id.as_str()))
                .filter_map(track_of)
                .collect();
            if !tracks.is_empty() {
                for v in &alternative.vias {
                    if track_of(v).is_some_and(|t| tracks.contains(&t)) {
                        changed |= same.insert(v.id.as_str());
                    }
                }
            }
        }
        let on_track = alternative
            .vias
            .iter()
            .any(|v| v.on.as_option().is_some() && same.contains(v.id.as_str()));
        let vias = own_vias
            .iter()
            .filter(|(id, _)| same.contains(id))
            .map(|(_, name)| name.clone())
            .collect();
        (on_track, vias)
    };
    for a in &alternative.accesses {
        let slot = a.pin.trim_start_matches('$');
        let Some(access) = bindings.accesses.get(slot) else {
            continue;
        };
        let (on_track, same_vias) = same_y_vias(&a.landing);
        let mut envelope = if on_track {
            access.envelope.clone()
        } else {
            Vec::new()
        };
        if access.own_vias {
            envelope.extend(same_vias);
        }
        found.accesses.push(graph::NativeAccess {
            name: namer.of(&a.id)?,
            pin: namer.of(&a.pin)?,
            landing: namer.of(&a.landing)?,
            side: a.side,
            envelope,
            ..Default::default()
        });
    }
    for g in &alternative.copper_groups {
        let edge = |e: Option<&CoverEdge>| -> Result<CoverEdge, String> {
            let e = e.expect("a checked cover's edge");
            Ok(CoverEdge {
                member: namer.of(&e.member)?,
                side: e.side,
                ..Default::default()
            })
        };
        let mut covers = Vec::new();
        for c in &g.covers {
            covers.push(CoverRect {
                owner: namer.of(&c.owner)?,
                left: MessageField::some(edge(c.left.as_option())?),
                bottom: MessageField::some(edge(c.bottom.as_option())?),
                right: MessageField::some(edge(c.right.as_option())?),
                top: MessageField::some(edge(c.top.as_option())?),
                ..Default::default()
            });
        }
        found.copper_groups.push(graph::CopperGroup {
            name: namer.of(&g.id)?,
            net: bindings.net.clone(),
            layer: namer.of(&g.layer)?,
            members: g
                .members
                .iter()
                .map(|m| namer.of(m))
                .collect::<Result<_, _>>()?,
            covers,
            area_waived: g
                .area_waived
                .iter()
                .map(|m| namer.of(m))
                .collect::<Result<_, _>>()?,
            ..Default::default()
        });
    }
    Ok(found)
}

/// `family` instantiated as the site `bindings.site`: each alternative that
/// `bindings` offer (`offered`), its items named `item_name`, its bindings of
/// the site's slots, `slot_name` of each of the family's via slots; refused
/// where a slot that an item names is unbound or no alternative is offered.
pub fn site(family: &ConstructionFamily, bindings: &Bindings) -> Result<graph::Site, String> {
    let via_slots: Vec<String> = family
        .slots
        .as_option()
        .map(|s| s.vias.clone())
        .unwrap_or_default();
    let mut alternatives = Vec::new();
    for alternative in &family.alternatives {
        if !offered(family, alternative, bindings) {
            continue;
        }
        let site = bindings.site.as_str();
        let alt = alternative.name.as_str();
        let name = move |id: &str| item_name(site, alt, id);
        let namer = Namer {
            bindings,
            name: &name,
        };
        let Items {
            nodes,
            segments,
            accesses,
            copper_groups,
        } = items(alternative, bindings, &namer)?;
        alternatives.push(graph::Alternative {
            name: alternative.name.clone(),
            preference_tier: alternative.preference_tier,
            nodes,
            segments,
            accesses,
            copper_groups,
            bindings: alternative
                .bindings
                .iter()
                .map(|b| graph::SlotBinding {
                    slot: slot_name(site, &b.slot),
                    node: name(&b.node),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }
    if alternatives.is_empty() {
        return Err(format!(
            "site {}: the intents and statements leave no alternative of {}",
            quoted(&bindings.site),
            quoted(&family.name)
        ));
    }
    Ok(graph::Site {
        name: bindings.site.clone(),
        family: family.name.clone(),
        slots: via_slots
            .iter()
            .map(|s| slot_name(&bindings.site, s))
            .collect(),
        alternatives,
        ..Default::default()
    })
}

/// The graph's name of the item `id` of the instance `instance` of
/// `alternative` of the chained site `site` (`chained`).
pub fn chained_item_name(site: &str, alternative: &str, instance: &str, id: &str) -> String {
    format!("{site}.{alternative}.{instance}.{id}")
}

/// What each instance of a chained site takes in one of the site's
/// alternatives (`Taking`): the alternative's name, and the family's
/// alternative that each instance takes, by the instance's key. Of a site
/// whose instances all take one alternative, it is that alternative's
/// name; instances of a line that stand either side of the family's own
/// asymmetry, as columns beyond a rail's end at each end of a strap's
/// span, each take their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taking {
    pub name: String,
    pub taken: BTreeMap<String, String>,
}

/// The takings of a chained site whose instances, by their keys `keys`,
/// all take the same alternative of `family`, one for each of its
/// alternatives (`uniformly`).
pub fn uniformly<'a>(
    family: &ConstructionFamily,
    keys: impl IntoIterator<Item = &'a str> + Clone,
) -> Vec<Taking> {
    family
        .alternatives
        .iter()
        .map(|a| Taking {
            name: a.name.clone(),
            taken: keys
                .clone()
                .into_iter()
                .map(|k| (k.to_string(), a.name.clone()))
                .collect(),
        })
        .collect()
}

/// `family` instantiated as one site `site` of several instances, each a
/// key and its bindings, as a family of one column along a line takes each
/// of several columns, one after another, an instance's slots bound to
/// another's items or to nodes that lie between two: each alternative that
/// every instance offers (`offered`), its items those of every instance,
/// named `chained_item_name`, its bindings each instance's, of the slots
/// `slot_name` of the instance's `Bindings.site` and each via slot; refused
/// where a slot that an item names is unbound, no alternative is offered by
/// all, or there is no instance.
pub fn chained(
    family: &ConstructionFamily,
    site: &str,
    instances: &[(String, Bindings)],
) -> Result<graph::Site, String> {
    let takings = uniformly(family, instances.iter().map(|(k, _)| k.as_str()));
    chained_taking(family, site, instances, &takings)
}

/// [`chained`], each of the site's alternatives one of `takings`, in which
/// each instance takes the family's alternative that it names
/// (`chained_taking`): offered where every instance offers the alternative
/// that it takes, its tier the greatest of theirs, its items named by the
/// site's alternative (`chained_item_name`).
pub fn chained_taking(
    family: &ConstructionFamily,
    site: &str,
    instances: &[(String, Bindings)],
    takings: &[Taking],
) -> Result<graph::Site, String> {
    if instances.is_empty() {
        return Err(format!("site {}: has no instance", quoted(site)));
    }
    let via_slots: Vec<String> = family
        .slots
        .as_option()
        .map(|s| s.vias.clone())
        .unwrap_or_default();
    let mut alternatives = Vec::new();
    'takings: for taking in takings {
        let mut taken: Vec<&Construction> = Vec::with_capacity(instances.len());
        for (key, bindings) in instances {
            let Some(name) = taking.taken.get(key) else {
                return Err(format!(
                    "site {}'s alternative {} takes nothing of the instance {}",
                    quoted(site),
                    quoted(&taking.name),
                    quoted(key)
                ));
            };
            let Some(alternative) = family.alternatives.iter().find(|a| &a.name == name) else {
                return Err(format!(
                    "site {}: {} has no alternative {}",
                    quoted(site),
                    quoted(&family.name),
                    quoted(name)
                ));
            };
            if !offered(family, alternative, bindings) {
                continue 'takings;
            }
            taken.push(alternative);
        }
        let alt = taking.name.as_str();
        let mut made = graph::Alternative {
            name: taking.name.clone(),
            preference_tier: taken.iter().map(|a| a.preference_tier).max().unwrap_or(0),
            ..Default::default()
        };
        for ((key, bindings), alternative) in instances.iter().zip(taken) {
            let name = move |id: &str| chained_item_name(site, alt, key, id);
            let namer = Namer {
                bindings,
                name: &name,
            };
            let Items {
                nodes,
                segments,
                accesses,
                copper_groups,
            } = items(alternative, bindings, &namer)?;
            made.nodes.extend(nodes);
            made.segments.extend(segments);
            made.accesses.extend(accesses);
            made.copper_groups.extend(copper_groups);
            made.bindings
                .extend(alternative.bindings.iter().map(|b| graph::SlotBinding {
                    slot: slot_name(&bindings.site, &b.slot),
                    node: name(&b.node),
                    ..Default::default()
                }));
        }
        alternatives.push(made);
    }
    if alternatives.is_empty() {
        return Err(format!(
            "site {}: the intents, statements and placement leave no alternative of {} that \
             every instance offers",
            quoted(site),
            quoted(&family.name)
        ));
    }
    Ok(graph::Site {
        name: site.to_string(),
        family: family.name.clone(),
        slots: instances
            .iter()
            .flat_map(|(_, b)| via_slots.iter().map(|s| slot_name(&b.site, s)))
            .collect(),
        alternatives,
        ..Default::default()
    })
}

/// The image of the site `from` of `family` on the site `onto` under the
/// correspondence `correspondence` by `transform`: each alternative of
/// `from` mapped onto its image in `onto`, each node of its own paired with
/// its image's, as the family's symmetry says; refused where `onto` lacks
/// an alternative's image, as different intents left it out.
pub fn image(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    from: &graph::Site,
    onto: &graph::Site,
) -> Result<graph::SiteImage, String> {
    image_paired(
        family,
        transform,
        correspondence,
        from,
        onto,
        &|a, b, map| {
            map.nodes
                .iter()
                .map(|p| graph::Pair {
                    first: item_name(&from.name, a, &p.first),
                    second: item_name(&onto.name, b, &p.second),
                    ..Default::default()
                })
                .collect()
        },
    )
}

/// The image of the chained site `from` of `family` on the chained site
/// `onto` (`chained`), as [`image`] gives one, each instance of `from`
/// paired with the instance of `onto` that `keys` pairs its key with.
pub fn chained_image(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    from: &graph::Site,
    onto: &graph::Site,
    keys: &[(String, String)],
) -> Result<graph::SiteImage, String> {
    let from_takings = uniformly(family, keys.iter().map(|(k, _)| k.as_str()));
    let onto_takings = uniformly(family, keys.iter().map(|(_, k)| k.as_str()));
    chained_image_taking(
        family,
        transform,
        correspondence,
        (from, &from_takings),
        (onto, &onto_takings),
        keys,
    )
}

/// [`chained_image`] of chained sites whose instances take what their
/// takings say (`chained_taking`): each alternative of `from` mapped onto
/// the alternative of `onto` in which each instance takes the image, as the
/// family's symmetry maps it, of what the instance that `keys` pairs with
/// it takes in `from`'s, each node of each instance's paired with its
/// image's; refused where `onto` offers no such alternative.
pub fn chained_image_taking(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    (from, from_takings): (&graph::Site, &[Taking]),
    (onto, onto_takings): (&graph::Site, &[Taking]),
    keys: &[(String, String)],
) -> Result<graph::SiteImage, String> {
    let taking_of = |takings: &'_ [Taking], site: &graph::Site, name: &str| {
        takings
            .iter()
            .find(|t| t.name == name)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "site {}'s alternative {} has no taking",
                    quoted(&site.name),
                    quoted(name)
                )
            })
    };
    let mut alternatives = Vec::new();
    for a in &from.alternatives {
        let taking = taking_of(from_takings, from, &a.name)?;
        // Of each pair of instances, the map of what `from`'s takes.
        let mut maps: Vec<(&str, &str, &ConstructionImage)> = Vec::with_capacity(keys.len());
        for (kf, ko) in keys {
            let taken = taking.taken.get(kf).ok_or_else(|| {
                format!("site {} has no instance {}", quoted(&from.name), quoted(kf))
            })?;
            maps.push((kf, ko, mapped(family, transform, taken)?));
        }
        let mut found = None;
        for b in &onto.alternatives {
            let there = taking_of(onto_takings, onto, &b.name)?;
            if maps
                .iter()
                .all(|(_, ko, map)| there.taken.get(*ko) == Some(&map.to))
            {
                found = Some(b);
                break;
            }
        }
        let Some(b) = found else {
            let to: Vec<&str> = maps.iter().map(|(_, _, m)| m.to.as_str()).collect();
            return Err(format!(
                "site {}'s alternative {} maps onto {} under {transform:?}, which {} doesn't offer",
                quoted(&from.name),
                quoted(&a.name),
                to.iter().map(|t| quoted(t)).collect::<Vec<_>>().join(", "),
                quoted(&onto.name)
            ));
        };
        alternatives.push(graph::AlternativeImage {
            alternative: a.name.clone(),
            image: b.name.clone(),
            nodes: maps
                .iter()
                .flat_map(|(kf, ko, map)| {
                    map.nodes.iter().map(move |p| graph::Pair {
                        first: chained_item_name(&from.name, &a.name, kf, &p.first),
                        second: chained_item_name(&onto.name, &b.name, ko, &p.second),
                        ..Default::default()
                    })
                })
                .collect(),
            ..Default::default()
        });
    }
    if alternatives.len() != onto.alternatives.len() {
        return Err(format!(
            "site {} offers {} alternatives and its image {} {}, where each maps onto one",
            quoted(&from.name),
            alternatives.len(),
            quoted(&onto.name),
            onto.alternatives.len()
        ));
    }
    Ok(graph::SiteImage {
        correspondence: correspondence.into(),
        site: onto.name.clone(),
        alternatives,
        ..Default::default()
    })
}

/// The chained sites `a` and `b` of `family` made each other's images, as
/// [`images`] makes two sites, `keys` pairing `a`'s instances' keys with
/// `b`'s; where `a` and `b` are one site, give it as `a` and no `b`.
pub fn chained_images(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    a: &mut graph::Site,
    b: Option<&mut graph::Site>,
    keys: &[(String, String)],
) -> Result<(), String> {
    let firsts = uniformly(family, keys.iter().map(|(k, _)| k.as_str()));
    let seconds = uniformly(family, keys.iter().map(|(_, k)| k.as_str()));
    match b {
        Some(b) => chained_images_taking(
            family,
            transform,
            correspondence,
            (a, &firsts),
            Some((b, &seconds)),
            keys,
        ),
        None => {
            let mut both = firsts;
            for (t, s) in both.iter_mut().zip(seconds) {
                t.taken.extend(s.taken);
            }
            chained_images_taking(family, transform, correspondence, (a, &both), None, keys)
        }
    }
}

/// [`chained_images`] of chained sites whose instances take what their
/// takings say (`chained_image_taking`).
pub fn chained_images_taking(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    (a, a_takings): (&mut graph::Site, &[Taking]),
    b: Option<(&mut graph::Site, &[Taking])>,
    keys: &[(String, String)],
) -> Result<(), String> {
    match b {
        Some((b, b_takings)) => {
            let back: Vec<(String, String)> =
                keys.iter().map(|(x, y)| (y.clone(), x.clone())).collect();
            let there = chained_image_taking(
                family,
                transform,
                correspondence,
                (&*a, a_takings),
                (&*b, b_takings),
                keys,
            )?;
            let again = chained_image_taking(
                family,
                transform,
                correspondence,
                (&*b, b_takings),
                (&*a, a_takings),
                &back,
            )?;
            a.images.push(there);
            b.images.push(again);
        }
        None => {
            let own = chained_image_taking(
                family,
                transform,
                correspondence,
                (&*a, a_takings),
                (&*a, a_takings),
                keys,
            )?;
            a.images.push(own);
        }
    }
    Ok(())
}

/// The image of `from` on `onto`, as [`image`] says, each alternative's
/// nodes paired by `pairs`, given the alternative, its image and the map.
fn image_paired(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    from: &graph::Site,
    onto: &graph::Site,
    pairs: &dyn Fn(&str, &str, &ConstructionImage) -> Vec<graph::Pair>,
) -> Result<graph::SiteImage, String> {
    let mut alternatives = Vec::new();
    for a in &from.alternatives {
        let map = mapped(family, transform, &a.name)?;
        if !onto.alternatives.iter().any(|b| b.name == map.to) {
            return Err(format!(
                "site {}'s alternative {} maps onto {} under {transform:?}, which {} doesn't offer",
                quoted(&from.name),
                quoted(&a.name),
                quoted(&map.to),
                quoted(&onto.name)
            ));
        }
        alternatives.push(graph::AlternativeImage {
            alternative: a.name.clone(),
            image: map.to.clone(),
            nodes: pairs(&a.name, &map.to, map),
            ..Default::default()
        });
    }
    if alternatives.len() != onto.alternatives.len() {
        return Err(format!(
            "site {} offers {} alternatives and its image {} {}, where each maps onto one",
            quoted(&from.name),
            alternatives.len(),
            quoted(&onto.name),
            onto.alternatives.len()
        ));
    }
    Ok(graph::SiteImage {
        correspondence: correspondence.into(),
        site: onto.name.clone(),
        alternatives,
        ..Default::default()
    })
}

/// The sites `a` and `b` of `family` made each other's images under the
/// correspondence `correspondence` by `transform`, each stating its image
/// on the other.
pub fn images(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    a: &mut graph::Site,
    b: &mut graph::Site,
) -> Result<(), String> {
    let there = image(family, transform, correspondence, a, b)?;
    let back = image(family, transform, correspondence, b, a)?;
    a.images.push(there);
    b.images.push(back);
    Ok(())
}

/// The site `s` of `family` made its own image under the correspondence
/// `correspondence` by `transform`, as a site that the transform maps onto
/// itself is.
pub fn self_image(
    family: &ConstructionFamily,
    transform: Transform,
    correspondence: &str,
    s: &mut graph::Site,
) -> Result<(), String> {
    let own = image(family, transform, correspondence, s, s)?;
    s.images.push(own);
    Ok(())
}

/// The plain construction that a placement outside `family`'s envelope
/// takes unconditionally, its items the graph's own: the envelope's
/// fallback alternative, or its image under MIRROR_X where `upper_right`,
/// the upper pin standing right of the lower one, and of a family of one
/// join its image under MIRROR_Y where `bindings.pin_below`; a via bound to
/// one slot named `slot_name` of it, so that the statements that name the
/// slot name it, every other item `<site>.<id>`. Refused where it binds two
/// slots to one via, which no plain via can be named for both, as a family
/// of one join's stacked via does: its writer keeps its own plain via there.
pub fn fallback(
    family: &ConstructionFamily,
    bindings: &Bindings,
    upper_right: bool,
) -> Result<Items, String> {
    let named = family
        .envelope
        .as_option()
        .map(|e| e.fallback_alternative.as_str())
        .unwrap_or_default();
    let chosen = if upper_right {
        mapped(family, Transform::MIRROR_X, named)?.to.as_str()
    } else {
        named
    };
    let one_join = family.slots.as_option().is_some_and(|s| s.pins.len() == 1);
    let chosen = if one_join && bindings.pin_below {
        mapped(family, Transform::MIRROR_Y, chosen)?.to.as_str()
    } else {
        chosen
    };
    let alternative = alternative(family, chosen)
        .ok_or_else(|| format!("family {} has no {}", quoted(&family.name), quoted(chosen)))?;
    let mut slot_of: HashMap<&str, &str> = HashMap::new();
    for b in &alternative.bindings {
        if slot_of.insert(b.node.as_str(), b.slot.as_str()).is_some() {
            return Err(format!(
                "family {}'s fallback {} binds two slots to {}",
                quoted(&family.name),
                quoted(chosen),
                quoted(&b.node)
            ));
        }
    }
    let site = bindings.site.as_str();
    let name = move |id: &str| match slot_of.get(id) {
        Some(slot) => slot_name(site, slot),
        None => format!("{site}.{id}"),
    };
    items(
        alternative,
        bindings,
        &Namer {
            bindings,
            name: &name,
        },
    )
}

#[cfg(test)]
#[path = "constructions_tests.rs"]
mod tests;
