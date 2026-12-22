// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What holds the routing to the placed rows beside the orders, and what
//! the `Expanded` says of the drawing as a whole, as Stick's expansion
//! writes each of a diagram (proposals/done/stick_hierarchy.md, Phase 3, P7):
//!
//! - `within`: the graph's `Within`, an item held across x within a rows'
//!   object, by its points, as Stick holds a column written between a
//!   band's ends within the band (expansion/orders.rs, `column_within`), or
//!   by its shapes on some layers, flush with an end, as Stick holds a
//!   strap's landing at its rail's end (expansion/run.rs, `rail_end`).
//! - `rail_bound` and `support`: the rows' objects that orders and withins
//!   name beside a row's bound (`bound`, routing.rs): a tap row's rail as
//!   the rows place it, `native.<row>.rail`, which Stick holds and orders
//!   metal on m1 against; and a pin's support, `native.<pin>`, which stands
//!   for its terminal as the rows place it, which Stick orders a column
//!   against where it passes a row's contacts or stands on a cell's pin,
//!   so that an order names a cell's pin that only `export` takes, which
//!   is no node of the graph.
//! - `top_to_bottom`: `Expanded.top_to_bottom`, asking for the block's fill
//!   to be mirrored across its drawn box's middle row as well as its axis,
//!   which Stick's expansion sets where a diagram's one frame states
//!   `mirror_y` without `within`.
//! - `alike`: the layout's statement `Alike`, gaps between rows held
//!   equal, which Stick's expansion states of each set of gaps that a
//!   diagram's symmetry statements keep each other's images, after the
//!   vias' cuts.
//!
//! Each refuses at its call what the lowering, the statements' check or
//! Stick's expansion would refuse of it.

use std::sync::Arc;

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{Within, within};
use placed_rust_proto::ledare::rows::gap::Gap;
use placed_rust_proto::ledare::rows::object::Role;
use procedural_host::{
    Call, Keywords, Place, bool_of, described, known_keywords, listed, nearest, no_keywords, str_of,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use statements::{Stated, Value as Written, Written as Statement};

use crate::handles::{handle, thing_of};
use crate::host::Layout;
use crate::recorder::{Goes, Recorder};
use crate::routing::{free, metal, new_name, placed_row, rank, rows_placed, thing_among, two};
use crate::stating::state;
use crate::things::{Kind, Thing, origin};
use crate::words::layout_call;

/// What a within holds by its shapes, as a refusal says it.
const HELD: &str = "a via or a segment, whose shapes a within holds, or with `points = True` a \
                    junction too, whose point it holds";

/// What a within holds its item within, as a refusal says it.
const OBJECT: &str = "a rows' object, `bound(row)`, `rail_bound(row)` or `support(pin)`";

/// The layers that `item`'s own shapes are on: a via's from its bottom to
/// its top, as its pads and cuts stand, a segment's and a junction's own.
fn item_layers(call: &Call, item: &Thing) -> Vec<String> {
    match &item.kind {
        Kind::Via(v) => match (rank(call, &v.bottom), rank(call, &v.top)) {
            (Some(bottom), Some(top)) => {
                let metals = &Layout::of(call.host).inputs.tech().pdk().layout.metals;
                metals[bottom.min(top)..=bottom.max(top)].to_vec()
            }
            _ => vec![v.bottom.clone(), v.top.clone()],
        },
        _ => item.layer().map(str::to_string).into_iter().collect(),
    }
}

/// The rows' object of the rail of the row that the argument `row` names,
/// `native.<row>.rail`, as a thing that orders and withins name, made
/// once: refused where the rows place none.
fn rail_object(call: &Call, row: Value) -> starlark::Result<Arc<Thing>> {
    let layout = Layout::of(call.host);
    let mut borrowed = layout.recorder.borrow_mut();
    let recorder = &mut *borrowed;
    let (name, row, place) = {
        let rows = rows_placed(call, &recorder.placed, "rail_bound")?;
        let (placed, declared) = placed_row(call, rows, &recorder.rows, row)?;
        let row = placed.name.clone();
        let object = rows
            .rows
            .objects
            .iter()
            .find(|o| o.row == row && o.role.as_known() == Some(Role::RAIL));
        let Some(object) = object else {
            return Err(call.fail(format!(
                "the rows place `{row}` with no rail: a tap row's rail, of `rail(...)`, or a row \
                 of resistors' or of a diode's body has one"
            )));
        };
        (object.name.clone(), row, declared.place.clone())
    };
    let what = format!("the rail of the row `{row}`, as the rows place it");
    made(
        call,
        recorder,
        &name,
        &row,
        Role::RAIL,
        &place,
        what,
        ", the rows' rail of the row,",
    )
}

/// The rows' object named `name` of `row`, of `role`, as a thing that
/// orders and withins name: the one that an earlier call made, or a new
/// one, made at `place`, its row's declaration, which `what` says; refused
/// where a thing of another kind took its name, which `of` says it is.
#[allow(clippy::too_many_arguments)]
fn made(
    call: &Call,
    recorder: &mut Recorder,
    name: &str,
    row: &str,
    role: Role,
    place: &Place,
    what: String,
    of: &str,
) -> starlark::Result<Arc<Thing>> {
    let routing = &mut recorder.routing;
    if let Some(thing) = routing.thing(name)
        && matches!(&thing.kind, Kind::Bound { role: r, .. } if *r == role)
    {
        return Ok(thing.clone());
    }
    free(call, routing, name, of)?;
    Ok(routing.make(
        name.to_string(),
        place,
        what,
        Kind::Bound {
            row: row.to_string(),
            role,
        },
    ))
}

/// The gaps of `alike`'s argument `gaps`, a list of two or more, each a
/// tuple or a list of two rows' names, the row above and the row below.
fn gaps_of(call: &Call, value: Value) -> starlark::Result<Vec<(String, String)>> {
    let wanted = "a list of gaps, each a tuple of the names of the row above it and the row \
                  below it";
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`gaps` is {}: {wanted}", described(value))));
    };
    let mut gaps = Vec::new();
    for item in list.content() {
        let pair = two(*item).and_then(|(a, b)| Some((a.unpack_str()?, b.unpack_str()?)));
        let Some((upper, lower)) = pair else {
            return Err(call.fail(format!("`gaps` holds {}: {wanted}", described(*item))));
        };
        gaps.push((upper.to_string(), lower.to_string()));
    }
    Ok(gaps)
}

/// The gaps that `gaps`, one `alike`'s, are held alike with: theirs and
/// every gap of each `alike` stated that shares a gap with them, or with
/// one that does, and so on, each once, in the order first stated, as the
/// lowering holds all of them one width, which the pinned ones' checks
/// read as one set ([`pinned_problem`]), as Stick's expansion checks each
/// set of gaps that the symmetry statements together keep images.
fn joined(recorder: &Recorder, gaps: &[(String, String)]) -> Vec<(String, String)> {
    let stated: Vec<&Vec<(String, String)>> = recorder
        .statements
        .iter()
        .zip(&recorder.origins)
        .filter_map(|(statement, stating)| match statement {
            Stated::Alike(alike) if stating.goes == Goes::Alike => Some(&alike.gaps),
            _ => None,
        })
        .collect();
    let mut found: Vec<(String, String)> = Vec::new();
    for gap in gaps {
        if !found.contains(gap) {
            found.push(gap.clone());
        }
    }
    let mut taken = vec![false; stated.len()];
    loop {
        let next = (0..stated.len())
            .find(|&k| !taken[k] && stated[k].iter().any(|gap| found.contains(gap)));
        let Some(k) = next else {
            return found;
        };
        taken[k] = true;
        for gap in stated[k] {
            if !found.contains(gap) {
                found.push(gap.clone());
            }
        }
    }
}

/// Refuses the gaps `gaps` that `alike` holds alike, a set that its calls
/// join ([`joined`]), where one is pinned and the rows place another pinned
/// one at another width, or one that isn't pinned wider than it, as no gap
/// can move to meet the pinned one, as Stick's expansion refuses the gaps
/// that a diagram's symmetry statements keep each other's images
/// (expansion/symmetry/image_gaps.rs, `check_pinned`): of a free gap between the two
/// rows of a bound that a passive row keeps beyond its neighbour, its least
/// width after the lowering's discovery (`row_gaps::floor`), not as placed;
/// and where the set holds every gap between a bound's two rows at its
/// pinned one's width, too near together for the bound. A gap that names no
/// two neighbouring rows the statements' check refused first.
fn pinned_problem(recorder: &Recorder, gaps: &[(String, String)]) -> Option<String> {
    let rows = &recorder.placed.as_ref()?.rows;
    let placed = &rows.rows;
    let frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
    let adjacent = row_gaps::adjacent(&frames);
    if adjacent.len() != rows.stated.len() {
        return None;
    }
    let index = |(upper, lower): &(String, String)| {
        adjacent
            .iter()
            .position(|&(u, v)| placed[u].name == *upper && placed[v].name == *lower)
    };
    let held: Vec<usize> = gaps.iter().filter_map(index).collect();
    let width = |k: usize| {
        let (u, v) = adjacent[k];
        let top = placed[u].envelope.as_option().map_or(0, |e| e.y0);
        let bottom = placed[v].envelope.as_option().map_or(0, |e| e.y1);
        top - bottom
    };
    let pinned = |k: usize| matches!(rows.stated[k].gap, Some(Gap::Nm(_)));
    let name = |k: usize| {
        let (u, v) = adjacent[k];
        format!(
            "the gap between `{}` and `{}`",
            placed[u].name, placed[v].name
        )
    };
    let gap_rows: Vec<row_gaps::Row<'_>> = placed
        .iter()
        .map(|r| {
            let e = r.envelope.as_option();
            row_gaps::Row {
                name: &r.name,
                offset: r.offset,
                bottom: e.map_or(0, |e| e.y0),
                top: e.map_or(0, |e| e.y1),
            }
        })
        .collect();
    let bounds: Vec<(&str, &str)> = rows
        .beyond
        .iter()
        .map(|b| (b.upper.as_str(), b.lower.as_str()))
        .collect();
    let bounded = row_gaps::bounded(&gap_rows, &adjacent, &bounds);
    // The least width of a gap after the lowering's discovery: as placed,
    // but a free one between a passive row's bound's two rows at least its
    // least and its stated least.
    let least_width = |k: usize| -> i64 {
        let (u, v) = adjacent[k];
        let stated = match rows.stated[k].gap {
            Some(Gap::AtLeast(nm)) => Some(row_gaps::Stated::AtLeast(nm)),
            _ => Some(row_gaps::Stated::Pinned),
        };
        let (upper, lower) = (&gap_rows[u], &gap_rows[v]);
        let floor = row_gaps::floor(upper, lower, stated, rows.least.get(k).copied(), bounded[k]);
        i64::try_from(row_gaps::width_at(upper, lower, floor)).unwrap_or(i64::MAX)
    };
    let first = *held.iter().find(|&&k| pinned(k))?;
    let at = width(first);
    if let Some(&other) = held.iter().find(|&&k| pinned(k) && width(k) != at) {
        return Some(format!(
            "`alike` holds {} and {} alike, by this call and those that share a gap with it, \
             but the rows place them {} nm and {at} nm apart, which the layout pins: state both \
             {} nm, or each at least that",
            name(other),
            name(first),
            width(other),
            width(other).max(at)
        ));
    }
    if let Some(&k) = held.iter().find(|&&k| !pinned(k) && least_width(k) > at) {
        return Some(format!(
            "the rows place {} {} nm apart, by the rules or its `least_gap`, wider than {}, \
             which `alike` holds it alike with, by this call and those that share a gap with \
             it, and the layout pins at {at} nm: state that one at least {} nm, or let this \
             one widen",
            name(k),
            least_width(k),
            name(first),
            least_width(k)
        ));
    }
    // Each passive row's bound beyond its neighbour whose gaps the layout
    // holds every one at a width, pinned or held alike, by any of its
    // `alike` calls so far, with a pinned one, a gap of this call's set
    // among them: those widths must stand its two rows as far apart as it
    // asks, as no gap between them may widen to hold it. Every set of the
    // calls together, as Stick's expansion checks the sets that the
    // symmetry statements keep images together.
    let sets: Vec<Vec<usize>> = recorder
        .statements
        .iter()
        .zip(&recorder.origins)
        .filter_map(|(statement, stating)| match statement {
            Stated::Alike(alike) if stating.goes == Goes::Alike => Some(&alike.gaps),
            _ => None,
        })
        .map(|gaps| joined(recorder, gaps).iter().filter_map(index).collect())
        .collect();
    let held_at = |k: usize| -> Option<i64> {
        if pinned(k) {
            return Some(width(k));
        }
        sets.iter()
            .filter(|set| set.contains(&k))
            .find_map(|set| set.iter().find(|&&j| pinned(j)).map(|&j| width(j)))
    };
    let at_row = |name: &str| gap_rows.iter().position(|r| r.name == name);
    for bound in &rows.beyond {
        let (Some(upper), Some(lower)) = (at_row(&bound.upper), at_row(&bound.lower)) else {
            continue;
        };
        let span: Vec<usize> = (0..adjacent.len())
            .filter(|&k| upper <= adjacent[k].0 && adjacent[k].1 <= lower)
            .collect();
        if !span.iter().any(|k| held.contains(k)) {
            continue;
        }
        let fixed: Option<Vec<i64>> = span.iter().map(|&k| held_at(k)).collect();
        let Some(fixed) = fixed.filter(|f| !f.is_empty()) else {
            continue;
        };
        let heights: i128 = (upper + 1..lower)
            .map(|r| i128::from(gap_rows[r].top) - i128::from(gap_rows[r].bottom))
            .sum();
        let have = fixed.iter().map(|&w| i128::from(w)).sum::<i128>() + heights;
        let need = row_gaps::width_at(&gap_rows[upper], &gap_rows[lower], i128::from(bound.least));
        if have < need {
            return Some(format!(
                "`alike` holds {} at {at} nm, which the layout pins, by this call and those that \
                 share a gap with it, and the layout holds every gap between `{}` and `{}` at a \
                 width, pinned or held alike with a pinned one by its `alike` calls, {have} nm \
                 between them in all, where {}, {need} nm: let one of those gaps widen, or pin \
                 them wider",
                name(first),
                bound.upper,
                bound.lower,
                bound.reason
            ));
        }
    }
    None
}

/// The holds' words.
#[starlark_module]
pub(crate) fn hold_words(builder: &mut GlobalsBuilder) {
    /// `item`, a via or a segment, or a junction by its points, held across
    /// x within `object`, a rows' object, as Stick's expansion holds a
    /// column within a band and a strap's landing at its rail's end: the
    /// graph's within (graph.proto's `Within`), its shapes on `layers`, or
    /// on all of them, between the object's edges, flush with its `end`,
    /// "left" or "right", where it names one; or where `points`, its
    /// points, a via's or a junction's, a segment's two ends', its wire and
    /// pads free to stand past the edges by up to half their width. Named
    /// `name` and labelled `label`, which the lowering's reasons give it, as
    /// a diagram's within carries its statement's text, each else by its
    /// text.
    fn within<'v>(
        #[starlark(require = pos)] item: Value<'v>,
        #[starlark(require = pos)] object: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "within")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "within",
            &keywords,
            &["end", "layers", "points", "name", "label"],
        )?;
        let points = match keywords.given("points") {
            None => false,
            Some(value) => bool_of(&call, "points", value)?,
        };
        let item = thing_among(&call, "item", item, &["via", "segment", "junction"], HELD)?;
        if matches!(item.kind, Kind::Junction { .. }) && !points {
            return Err(call.fail(format!(
                "`item` is the junction `{}`, which only a within by its points holds, as its \
                 shapes are those of the vias and the wires' ends that stand at it: give \
                 `points = True`",
                item.name
            )));
        }
        let object = thing_among(
            &call,
            "object",
            object,
            &["bound", "rail_bound", "support"],
            OBJECT,
        )?;
        let ends = "\"left\" or \"right\", the object's edge that it stands flush with, or None \
                    for neither";
        let end = match keywords.given("end") {
            None => within::End::NEITHER,
            Some(value) => match str_of(&call, "end", value, ends)? {
                "left" => within::End::LEFT,
                "right" => within::End::RIGHT,
                _ => return Err(call.fail(format!("`end` is {}: {ends}", value.to_repr()))),
            },
        };
        let mut layers: Vec<String> = Vec::new();
        if let Some(value) = keywords.given("layers") {
            let wanted = "a list of metals, each a str";
            let Some(list) = ListRef::from_value(value) else {
                return Err(call.fail(format!("`layers` is {}: {wanted}", described(value))));
            };
            let own = item_layers(&call, &item);
            for layer in list.content() {
                let (layer, _) = metal(&call, "layers", *layer)?;
                if layers.contains(&layer) {
                    return Err(call.fail(format!("`layers` names {layer} twice: each layer once")));
                }
                if !own.contains(&layer) {
                    return Err(call.fail(format!(
                        "`layers` names {layer}, where the {} `{}` has no shape, its own being on \
                         {}: a within holds an item's own shapes on its layers",
                        item.word(),
                        item.name,
                        listed(&own)
                    )));
                }
                layers.push(layer);
            }
        }
        if points && end != within::End::NEITHER {
            let side = if end == within::End::LEFT {
                "left"
            } else {
                "right"
            };
            return Err(call.fail(format!(
                "`end` is \"{side}\" and `points` True: a within by its points takes no end, as a \
                 point flush with the object's {side} edge would put half of its item past it"
            )));
        }
        if points && !layers.is_empty() {
            return Err(call.fail(format!(
                "`layers` names {} and `points` is True: a within by its points names no layers, \
                 as it holds no shape whose layer they would choose",
                listed(&layers)
            )));
        }
        let mut text = format!("within({:?}, {:?}", item.name, object.name);
        match end {
            within::End::LEFT => text.push_str(", end = \"left\""),
            within::End::RIGHT => text.push_str(", end = \"right\""),
            _ => {}
        }
        if !layers.is_empty() {
            text.push_str(&format!(", layers = {layers:?}"));
        }
        if points {
            text.push_str(", points = True");
        }
        text.push(')');
        let label = match keywords.given("label") {
            None => text.clone(),
            Some(value) => {
                let wanted = "how the lowering's reasons name the within, a str of one character \
                              or more, or None for its text";
                let label = str_of(&call, "label", value, wanted)?;
                if label.is_empty() {
                    return Err(call.fail(format!("`label` is \"\": {wanted}")));
                }
                label.to_string()
            }
        };
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        let name = match keywords.given("name") {
            None => {
                free(&call, &recorder.routing, &text, ", a within's by its text,")?;
                text
            }
            Some(value) => new_name(&call, &recorder.routing, value, "within")?,
        };
        let routing = &mut recorder.routing;
        routing.graph.withins.push(Within {
            name: name.clone(),
            item: item.name.clone(),
            object: object.name.clone(),
            end: EnumValue::from(end),
            layers: layers.clone(),
            label,
            points,
            ..Default::default()
        });
        let how = match (end, points) {
            (_, true) => ", by its points".to_string(),
            (within::End::LEFT, _) => ", flush with its left edge".to_string(),
            (within::End::RIGHT, _) => ", flush with its right edge".to_string(),
            _ => String::new(),
        };
        let on = if layers.is_empty() {
            String::new()
        } else {
            format!(" on {}", layers.join(", "))
        };
        let what = format!(
            "the hold of `{}` within `{}`{on}{how}, as `within` states it",
            item.name, object.name
        );
        routing.withins.push(origin(&name, &call.place, &what));
        routing.names.insert(name, call.place.clone());
        Ok(Value::new_none())
    }

    /// The tap row `row`'s rail as the rows place it, `native.<row>.rail`,
    /// a rows' object that orders and withins name, against which Stick's
    /// expansion holds and orders what has metal on m1 by the row, where
    /// the row's `bound` stands for its own layers.
    fn rail_bound<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "rail_bound")?;
        no_keywords(&call, "rail_bound", kwargs)?;
        let thing = rail_object(&call, row)?;
        Ok(handle(&thing, eval.heap()))
    }

    /// The support of `pin`, a pin of the placed rows by its name, or a
    /// terminal's, `native.<pin>`, a rows' object that stands for the pin's
    /// terminal as the rows place it, which orders and withins name: a
    /// contact's, a passive's terminal's or a cell's pin's, as Stick's
    /// expansion orders a column against the contacts that it passes or a
    /// cell's pin that it stands on. So an order names a pin that nothing of
    /// the graph meets: a contact by its name, which no terminal joins, or
    /// a cell's pin that only `export` takes, which is no node of the graph.
    fn support<'v>(
        #[starlark(require = pos)] pin: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "support")?;
        no_keywords(&call, "support", kwargs)?;
        let wanted = "a pin of the placed rows by its name, a str, or a terminal, of \
                      `terminal(...)`, `contacts(...)` or `gate(...)`";
        let source = match (pin.unpack_str(), thing_of(pin)) {
            (Some(source), _) => source.to_string(),
            (None, Some(thing)) => match &thing.kind {
                Kind::Terminal(t) => t.source.clone(),
                _ => {
                    return Err(call.fail(format!(
                        "`pin` is the {} `{}`: {wanted}",
                        thing.word(),
                        thing.name
                    )));
                }
            },
            (None, None) => {
                return Err(call.fail(format!("`pin` is {}: {wanted}", described(pin))));
            }
        };
        let layout = Layout::of(call.host);
        let thing = {
            let mut borrowed = layout.recorder.borrow_mut();
            let recorder = &mut *borrowed;
            let rows = rows_placed(&call, &recorder.placed, "support")?;
            if !rows.rows.pins.iter().any(|p| p.name == source) {
                // A source's or drain's contact of a region that the rows
                // draw without a contact: the region's words.
                if let Some(refusal) =
                    rows::uncontacted::missed_pin(&rows.rows.rows, &source, "this support")
                {
                    return Err(call.fail(format!(
                        "`pin` is {source:?}, which is no pin of the placed rows: {refusal}"
                    )));
                }
                let names = rows.rows.pins.iter().map(|p| p.name.as_str());
                let hint = match nearest(&source, names) {
                    Some(near) => format!(": the nearest is `{near}`"),
                    None => ": `place_rows`' value's `pins` names each".to_string(),
                };
                return Err(call.fail(format!(
                    "`pin` is {source:?}, which is no pin of the placed rows{hint}"
                )));
            }
            let name = format!("native.{source}");
            let object = rows
                .rows
                .objects
                .iter()
                .find(|o| o.name == name && o.role.as_known() == Some(Role::SUPPORT));
            let Some(object) = object else {
                let rail = rows
                    .rows
                    .rows
                    .iter()
                    .find(|r| r.rail.as_option().is_some_and(|rail| rail.name == source));
                let hint = match rail {
                    Some(row) => format!(
                        ": a tap row's rail stands for itself, `rail_bound({:?})`",
                        row.name
                    ),
                    None => String::new(),
                };
                return Err(call.fail(format!(
                    "the rows place no support of the pin `{source}`{hint}"
                )));
            };
            let row = object.row.clone();
            let place = recorder
                .row(&row)
                .map_or_else(|| call.place.clone(), |declared| declared.place.clone());
            let what = format!("the support of the rows' pin `{source}`, as the rows place it");
            made(
                &call,
                recorder,
                &name,
                &row,
                Role::SUPPORT,
                &place,
                what,
                ", the rows' support of the pin,",
            )?
        };
        Ok(handle(&thing, eval.heap()))
    }

    /// Asks for the block's fill to be mirrored across its drawn box's middle
    /// row as well as across its axis (`Expanded.top_to_bottom`, copied to
    /// `Cell.top_to_bottom`), as a one-frame stick diagram does by `mirror_y`
    /// without `within`. Suits a drawing that is its own image top to bottom
    /// or by a half turn; nothing checks the drawing against it. `axis`, a
    /// str, of a subcell's own layout alone, names what establishes the
    /// height about which the drawing is its own image, as a frame among
    /// several names it: a rail, a `mirror_y` correspondence, or a row of
    /// cells whose subcell is its own image top to bottom
    /// (`Expanded.top_to_bottom_axes`), which a subcell's own drawing
    /// records in its cell for a frame of its placer that relies on it; the
    /// checks after the run hold it to the rows, and refuse it of the
    /// block's own layout, whose fill is mirrored about its drawn box's
    /// middle row.
    fn top_to_bottom<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "top_to_bottom")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "top_to_bottom", &keywords, &["axis"])?;
        let axis = match keywords.get("axis") {
            None => None,
            Some(value) => Some(
                str_of(
                    &call,
                    "axis",
                    value,
                    "the name of a rail, of a `mirror_y` correspondence, or of a row of cells \
                     whose subcell is its own image top to bottom, whose height the drawing is \
                     its own image about",
                )?
                .to_string(),
            ),
        };
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        if let Some(first) = &recorder.top_to_bottom {
            return Err(call.fail(format!(
                "`top_to_bottom` is stated twice, first at line {}",
                call.line(first)
            )));
        }
        recorder.top_to_bottom = Some(call.place.clone());
        recorder.top_to_bottom_axis = axis;
        Ok(Value::new_none())
    }

    /// The gaps `gaps`, each two neighbouring rows' names, the upper first,
    /// held equal, for `why` (`Alike`), as Stick's expansion holds the gaps
    /// that a diagram's symmetry statements keep each other's images:
    /// checked as `Layout.state` checks it, once the rows are placed, and
    /// refused where the rows place two pinned ones apart, or another wider
    /// than a pinned one, which no gap can move to meet.
    fn alike<'v>(
        #[starlark(require = pos)] gaps: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "alike")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "alike", &keywords, &["why"])?;
        let layout = Layout::of(call.host);
        rows_placed(&call, &layout.recorder.borrow().placed, "alike")?;
        let gaps = gaps_of(&call, gaps)?;
        let why = keywords
            .get("why")
            .ok_or_else(|| call.fail("`alike` takes `why = `, which is left out"))?;
        let why = str_of(
            &call,
            "why",
            why,
            "the reason, a str, which the sign-off table names",
        )?;
        let statement = Statement::Alike {
            gaps: Written::Tuple(
                gaps.iter()
                    .map(|(upper, lower)| Written::tuple(&[upper.clone(), lower.clone()]))
                    .collect(),
            ),
            why: Written::Str(why.into()),
        };
        state(&call, &statement, Some(Goes::Alike))?;
        let recorder = layout.recorder.borrow();
        if let Some(words) = pinned_problem(&recorder, &joined(&recorder, &gaps)) {
            return Err(call.fail(words));
        }
        Ok(Value::new_none())
    }
}

#[cfg(test)]
#[path = "holds_tests.rs"]
mod tests;
