// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's words, as `#[starlark_module]` functions
//! (proposals/done/procedural_layouts.md, "The routing"): each makes the things
//! that `Design`'s method of the same use made, records them
//! ([`Routing`](crate::things::Routing)) and writes them into the graph in
//! the order of its calls, and gives their handles (handles.rs).
//!
//! - `terminal`, `contacts` and `gate`: nodes at the rows' pins, `Design.pin`
//!   and Stick's words for a row's contacts and gate straps, each contact a
//!   terminal named by its source, once however many calls name it; a row
//!   of cells' contacts its cells' pins, each a node of the graph once
//!   something meets it, as Stick's expansion writes a cell's pin at the
//!   join that takes it.
//! - `bound`: a row's bound, the rows' object that orders name.
//! - `junction`, `boundary`, `via` and `land`: the other nodes, `land` on a
//!   collector's track or at a cell's pin.
//! - `segment`: `Design.wire`, one straight segment between two points.
//! - `access` and `collect`: `Design.access` and `Design.collect`, named as
//!   they name their parts.
//! - `reach`: a terminal's escape to a turn and a piece along the track to
//!   the via that another terminal's access lands on, and the copper group
//!   that joins the two (graph.proto's `CopperGroup`), named as an access
//!   names its parts.
//! - `image`, images.rs': `Design.transform`, the image of a list of things
//!   under a transform, each of their terminals attached to its image.
//! - `export`, `left_of` and `above`: a port's pin, a cell's pin passed
//!   through as Stick's `pass_through` passes one, and Stick's orders of
//!   two things or more, the graph's nodes and segments and the rows'
//!   objects (holds.rs), of their own shapes alone where `own`, as Stick's
//!   expansion orders a column's run.
//! - `most_gap`: Stick's bound of two things at most a distance apart,
//!   along x, or along y where `along = "y"`, the graph's distance.
//!
//! Each refuses at its call what `Design`'s method refused, in the host's
//! words, and what the placed rows lack, naming the nearest; a via's
//! `cuts` is stated as `two_cuts` at the call (stating.rs).

use std::sync::Arc;

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::PassedPin;
use graph_rust_proto::ledare::routing::{Distance, Export, SpatialOrder, spatial_order};
use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
use placed_rust_proto::ledare::rows::object::Role;
use procedural_host::{
    Call, Keywords, Place, bool_of, described, known_keywords, listed, nearest, no_keywords,
    str_of, strs,
};
use rows::declarations::{CellRow, Half, PinFilter, SiteCandidate, resolve_pin_site_filter};
use rows::native::Native;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::{AllocList, ListRef};
use starlark::values::tuple::{TupleRef, UnpackTuple};

use crate::cells::{parse_pin_or_site_entry, parse_site_keys_filter};
use crate::handles::{handle, thing_of};
use crate::host::Layout;
use crate::interface::PlacedSiteValue;
use crate::recorder::{Declared, Placed};
use crate::rows::ScriptRowScope;
use crate::stating::state_cuts;
use crate::things::{
    Access, Area, Axis, Collector, Edge, Kind, On, Reach, Routing, Segment, Terminal, Thing, Via,
    Way, origin,
};
use crate::values::RowValue;
use crate::words::{int_of, layout_call};

/// The placed rows, `placed`, which `word` reads; refused before
/// `place_rows`.
pub(crate) fn rows_placed<'r>(
    call: &Call,
    placed: &'r Option<Placed>,
    word: &str,
) -> starlark::Result<&'r Placed> {
    placed.as_ref().ok_or_else(|| {
        call.fail(format!(
            "`{word}` reads the placed rows: call `place_rows` first"
        ))
    })
}

/// A fault of Ledare's, which no script's input reaches: the call's failure
/// that says so.
pub(crate) fn fault(call: &Call, what: &str) -> starlark::Error {
    call.fail(format!("{what}, a fault of Ledare's"))
}

/// The line of `place`, as a refusal names it.
fn line(call: &Call, place: &Place) -> u32 {
    call.line(place)
}

/// Refuses `name`, which `of` says what it names, where a call took it
/// already.
pub(crate) fn free(call: &Call, routing: &Routing, name: &str, of: &str) -> starlark::Result<()> {
    match routing.named(name) {
        Some(place) => Err(call.fail(format!(
            "the name `{name}`{of} is given twice, first at line {}",
            line(call, place)
        ))),
        None => Ok(()),
    }
}

/// A new thing's name, the argument `name`, of a `word`: a str of one
/// character or more that doesn't begin with `$`, the lowering's own, holds
/// no `/`, which separates a subcell's path from the name of a thing of its
/// own where the block's parameters name its vias (`single_cuts`' `at`,
/// plan.rs, `owner_of`), and that no call took.
pub(crate) fn new_name(
    call: &Call,
    routing: &Routing,
    value: Value,
    word: &str,
) -> starlark::Result<String> {
    let name = str_of(call, "name", value, &format!("the {word}'s name, a str"))?;
    if name.is_empty() {
        return Err(call.fail(format!(
            "`name` is \"\": a {word}'s name is a str of one character or more"
        )));
    }
    if name.starts_with('$') {
        return Err(call.fail(format!(
            "`name` is {}: a name that begins with `$` is the lowering's own",
            value.to_repr()
        )));
    }
    if name.contains('/') {
        return Err(call.fail(format!(
            "`name` is {}: a name holds no `/`, which separates a subcell's path from the \
             name of a via of its own where the block's parameters name it, as \
             `upper/vss_landing` in `single_cuts`' `at`",
            value.to_repr()
        )));
    }
    free(call, routing, name, "")?;
    Ok(name.to_string())
}

/// The PDK's metals, bottom up.
fn metals<'a>(call: &Call<'a, '_>) -> &'a [String] {
    &Layout::of(call.host).inputs.tech().pdk().layout.metals
}

/// The metal of the argument `argument`, one of the PDK's, and its place
/// among them, bottom up.
pub(crate) fn metal(
    call: &Call,
    argument: &str,
    value: Value,
) -> starlark::Result<(String, usize)> {
    let all = metals(call);
    let pdk = Layout::of(call.host).inputs.tech().name();
    let wanted = format!("a metal of {pdk}'s, {}", listed(all));
    let name = str_of(call, argument, value, &wanted)?;
    match all.iter().position(|m| m == name) {
        Some(at) => Ok((name.to_string(), at)),
        None => Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr()))),
    }
}

/// The place of `layer` among the PDK's metals, where it is one.
pub(crate) fn rank(call: &Call, layer: &str) -> Option<usize> {
    metals(call).iter().position(|m| m == layer)
}

/// The keyword `keyword` of a call of `word`, which the word requires.
pub(crate) fn required<'v>(
    call: &Call,
    word: &str,
    keywords: &Keywords<'v>,
    keyword: &str,
) -> starlark::Result<Value<'v>> {
    keywords
        .get(keyword)
        .ok_or_else(|| call.fail(format!("`{word}` takes `{keyword} = `, which is left out")))
}

/// The thing of the argument `argument`, a handle of one of `kinds`, which
/// `wanted` says.
pub(crate) fn thing_among(
    call: &Call,
    argument: &str,
    value: Value,
    kinds: &[&str],
    wanted: &str,
) -> starlark::Result<Arc<Thing>> {
    match thing_of(value) {
        Some(thing) if kinds.contains(&thing.word()) => Ok(thing),
        Some(thing) => Err(call.fail(format!(
            "`{argument}` is the {} `{}`: {wanted}",
            thing.word(),
            thing.name
        ))),
        None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
    }
}

/// The kinds of the points, the nodes that a segment ends at.
const POINTS: [&str; 4] = ["terminal", "junction", "via", "boundary"];

/// What a point is, as a refusal says it.
const POINT: &str = "a point, a terminal, a junction, a via or a boundary";

/// The point of the argument `argument`.
fn point(call: &Call, argument: &str, value: Value) -> starlark::Result<Arc<Thing>> {
    thing_among(call, argument, value, &POINTS, POINT)
}

/// The terminal of the argument `argument`.
pub(crate) fn terminal_of(
    call: &Call,
    argument: &str,
    value: Value,
) -> starlark::Result<Arc<Thing>> {
    thing_among(
        call,
        argument,
        value,
        &["terminal"],
        "a terminal, of `terminal(...)`, `contacts(...)` or `gate(...)`",
    )
}

/// The way of the argument `argument`, one of `ways`, which `wanted` says.
fn way_of(
    call: &Call,
    argument: &str,
    value: Value,
    ways: &[Way],
    wanted: &str,
) -> starlark::Result<Way> {
    let word = str_of(call, argument, value, wanted)?;
    match Way::named(word).filter(|way| ways.contains(way)) {
        Some(way) => Ok(way),
        None => Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr()))),
    }
}

/// The side that an escape leaves its terminal on.
const SIDES: &str = "\"up\" or \"down\", the side that the escape leaves its terminal on";

/// The axis of a via's two cuts that the keyword `cuts` states, None where
/// it is absent or None, for the lowering's choice.
pub(crate) fn cuts_of(call: &Call, keywords: &Keywords) -> starlark::Result<Option<Axis>> {
    let Some(value) = keywords.given("cuts") else {
        return Ok(None);
    };
    let wanted = "\"two_x\" or \"two_y\", a via's room for two cuts side by side or one above \
                  the other, or None for the lowering's choice";
    match str_of(call, "cuts", value, wanted)? {
        "two_x" => Ok(Some(Axis::X)),
        "two_y" => Ok(Some(Axis::Y)),
        "one" => Err(call.fail(
            "`cuts` is \"one\": a script's block states its single cuts in its parameters, as a \
             layout generator's does, so that its sign-off lists each with its reason",
        )),
        _ => Err(call.fail(format!("`cuts` is {}: {wanted}", value.to_repr()))),
    }
}

/// The rows' pin `source` of the placed rows: its net, its metal and its
/// window; or the call's failure, naming the nearest.
fn pin_of(call: &Call, placed: &Placed, source: &str) -> starlark::Result<(String, String, Rect)> {
    let found = placed.rows.pins.iter().find(|pin| pin.name == source);
    let Some(pin) = found else {
        // A source's or drain's contact of a region that the rows draw
        // without a contact: the region's words, which name the `.`.
        if let Some(refusal) =
            rows::uncontacted::missed_pin(&placed.rows.rows, source, "this terminal")
        {
            return Err(call.fail(format!(
                "`source` is {source:?}, which is no pin of the placed rows: {refusal}"
            )));
        }
        let near = nearest(source, placed.rows.pins.iter().map(|p| p.name.as_str()));
        let hint = match near {
            Some(near) => format!(": the nearest is `{near}`"),
            None => ": `place_rows`' value's `pins` names each".to_string(),
        };
        return Err(call.fail(format!(
            "`source` is {source:?}, which is no pin of the placed rows{hint}"
        )));
    };
    let shape = pin.shape.as_option().cloned().unwrap_or_default();
    let rect = shape.rect.as_option().cloned().unwrap_or_default();
    Ok((shape.net, shape.layer, rect))
}

/// The placed row named `row`, the argument `row`, of `placed`, with its
/// declaration among `declared`; or the call's failure, naming the nearest.
pub(crate) fn placed_row<'r>(
    call: &Call,
    placed: &'r Placed,
    declared: &'r [Declared],
    value: Value,
) -> starlark::Result<(&'r placed_rust_proto::ledare::rows::Row, &'r Declared)> {
    let owned_name;
    let name: &str = match RowValue::from_value(value) {
        Some(given) => {
            owned_name = given.name.clone();
            owned_name.as_str()
        }
        None => str_of(call, "row", value, "a row's name, a str")?,
    };
    let row = placed.rows.rows.iter().find(|r| r.name == name);
    let declared = declared.iter().find(|d| d.name == name);
    match (row, declared) {
        (Some(row), Some(declared)) => Ok((row, declared)),
        _ => {
            let names = placed.rows.rows.iter().map(|r| r.name.as_str());
            let hint = match nearest(name, names) {
                Some(near) => format!("the nearest is `{near}`"),
                None => format!(
                    "they are {}",
                    listed(
                        &placed
                            .rows
                            .rows
                            .iter()
                            .map(|r| r.name.as_str())
                            .collect::<Vec<_>>()
                    )
                ),
            };
            Err(call.fail(format!(
                "`row` is {name:?}, which is no row of the placed rows: {hint}"
            )))
        }
    }
}

/// Whether `declared` is a row of resistors, of a capacitor, of capacitor
/// units or of a diode.
fn passive(declared: &Native) -> bool {
    matches!(
        declared,
        Native::Resistors(_)
            | Native::Capacitors(_)
            | Native::CapacitorUnits(_)
            | Native::Diodes(_)
    )
}

/// Whether the rows' pin `source` of `placed` is a pin of a row of cells'
/// cell, by its row (`Rows.anchors`) among `declared`.
fn at_cell(placed: &Placed, declared: &[Declared], source: &str) -> bool {
    let row = placed
        .rows
        .anchors
        .iter()
        .find(|anchor| anchor.name == source)
        .map(|anchor| anchor.row.as_str());
    row.and_then(|row| declared.iter().find(|d| d.name == row))
        .is_some_and(|d| matches!(d.row, Native::Instances(_)))
}

/// Refuses routing landings (`contacts` / `terminal`) to a checked child site
/// whose exact `CanonicalRegion` is nonrectangular.
fn check_rectangular_contact(
    call: &Call,
    contact: &placed_rust_proto::ledare::rows::Contact,
) -> starlark::Result<()> {
    if !contact.checked_site {
        return Ok(());
    }
    let Some(region) = contact.site_region.as_option() else {
        return Ok(());
    };
    let Ok(parsed) = physical_interface::Region::from_proto_normalized(region) else {
        return Ok(());
    };
    if !parsed.is_rectangle() {
        let site_desc = if contact.site_key.is_empty() {
            format!("{}.{}", contact.device, contact.terminal)
        } else {
            format!(
                "{}.{} (site {:?})",
                contact.device, contact.terminal, contact.site_key
            )
        };
        return Err(call.fail(format!(
            "cannot route to nonrectangular site {site_desc}: routing landings currently require \
             rectangular sites"
        )));
    }
    Ok(())
}

/// Extract the exact canonical region of a checked placed contact (or `None`
/// for legacy/device contacts).
fn checked_site_region_of(
    contact: &placed_rust_proto::ledare::rows::Contact,
) -> Option<physical_interface::Region> {
    if !contact.checked_site {
        return None;
    }
    if let Some(proto_region) = contact.site_region.as_option()
        && let Ok(region) = physical_interface::Region::from_proto_normalized(proto_region)
    {
        return Some(region);
    }
    let rect = contact.shape.as_option()?.rect.as_option()?;
    if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
        return None;
    }
    let proto = physical_interface_rust_proto::ledare::CanonicalRegion {
        slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
            x0: rect.x0,
            x1: rect.x1,
            y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                y0: rect.y0,
                y1: rect.y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    physical_interface::Region::from_proto_normalized(&proto).ok()
}

/// Parses optional `only`, `without`, `only_sites`, or `without_sites`
/// keywords on `contacts(...)`.
fn parse_contacts_filter(
    call: &Call,
    keywords: &Keywords<'_>,
) -> starlark::Result<Option<PinFilter>> {
    let only = keywords.given("only");
    let without = keywords.given("without");
    let only_sites = keywords.given("only_sites");
    let without_sites = keywords.given("without_sites");
    let count = usize::from(only.is_some())
        + usize::from(without.is_some())
        + usize::from(only_sites.is_some())
        + usize::from(without_sites.is_some());
    if count > 1 {
        return Err(call.fail(
            "`contacts` takes at most one of `only`, `without`, `only_sites`, or `without_sites`",
        ));
    }
    match (only, without, only_sites, without_sites) {
        (None, None, None, None) => Ok(None),
        (Some(val), None, None, None) | (None, Some(val), None, None) => {
            let keyword = if only.is_some() { "only" } else { "without" };
            let Some(list) = ListRef::from_value(val) else {
                return Err(call.fail(format!(
                    "`{keyword}` is {}: a non-empty list of pins, each \"instance.pin\" or \
                     `site(\"instance.pin\", \"key\")`",
                    described(val)
                )));
            };
            if list.content().is_empty() {
                return Err(call.fail(format!(
                    "`{keyword}` is empty: name one or more pins as \"instance.pin\""
                )));
            }
            let mut parsed = Vec::with_capacity(list.content().len());
            for item in list.content() {
                parsed.push(parse_pin_or_site_entry(call, keyword, *item)?);
            }
            Ok(Some(if only.is_some() {
                PinFilter::Only(parsed)
            } else {
                PinFilter::Without(parsed)
            }))
        }
        (None, None, Some(val), None) => Ok(Some(parse_site_keys_filter(call, "only_sites", val)?)),
        (None, None, None, Some(val)) => {
            Ok(Some(parse_site_keys_filter(call, "without_sites", val)?))
        }
        _ => unreachable!("checked above"),
    }
}

/// The terminals of `row`'s contacts of `kind` on `net`, left to right, as
/// `contacts` and `gate` give them: each the one that an earlier call made
/// of its contact, or a new one, named by its source, its native area
/// `auto` where it is a transistor's, as a bundle's, else off, as Stick's
/// expansion makes a contact's pin. A row of cells' contacts are its
/// cells' pins on `net`, terminals and rails alike, which the graph holds
/// once something meets them (`Terminal::cell`).
fn contact_terminals<'v>(
    call: Call,
    word: &str,
    row: Value<'v>,
    net: Value<'v>,
    kwargs: DictRef<'v>,
    gates: bool,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let filter = if gates {
        no_keywords(&call, word, kwargs)?;
        None
    } else {
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            word,
            &keywords,
            &["only", "without", "only_sites", "without_sites"],
        )?;
        parse_contacts_filter(&call, &keywords)?
    };
    let layout = Layout::of(call.host);
    let made = {
        let mut borrowed = layout.recorder.borrow_mut();
        let recorder = &mut *borrowed;
        let rows = rows_placed(&call, &recorder.placed, word)?;
        let (placed, declared_row) = placed_row(&call, rows, &recorder.rows, row)?;
        let declared = &declared_row.row;
        let net = str_of(&call, "net", net, "a net's name, a str")?;
        // A net that the schematic hasn't, before the row's contacts of
        // it, which it has none of, as Stick's front end holds a join's.
        if let Some(wrong) = layout.inputs.net_problem(net) {
            return Err(call.fail(wrong));
        }
        if !declared_row.subcells.is_empty()
            && let Some(PinFilter::Only(_) | PinFilter::Without(_)) = &filter
        {
            let keyword = match &filter {
                Some(PinFilter::Only(_)) => "only",
                Some(PinFilter::Without(_)) => "without",
                _ => unreachable!(),
            };
            let sub_names: Vec<&str> = declared_row
                .subcells
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            let mut site_keys: Vec<String> = Vec::new();
            for pi in &placed.placed_instances {
                if pi.is_subcell
                    && let Some(port) = pi.ports.iter().find(|p| p.name == net)
                {
                    for cname in &port.contacts {
                        if let Some(c) = placed.contacts.iter().find(|c| c.name == *cname)
                            && !c.site_key.is_empty()
                        {
                            site_keys.push(format!("{:?}", c.site_key));
                        }
                    }
                }
            }
            let site_hint = if site_keys.is_empty() {
                String::new()
            } else {
                format!(
                    " (available site keys on {net:?}: {})",
                    site_keys.join(", ")
                )
            };
            return Err(call.fail(format!(
                "`{}` places private subcell `{}`: `{keyword}` filters schematic instance pins, \
                 not a subcell's row; use `only_sites` or `without_sites` on `{}` \
                 instead{site_hint}",
                placed.name,
                sub_names.join(", "),
                placed.name
            )));
        }
        if declared_row.subcells.is_empty()
            && let Some(PinFilter::Only(pins) | PinFilter::Without(pins)) = &filter
        {
            let keyword = match &filter {
                Some(PinFilter::Only(_)) => "only",
                Some(PinFilter::Without(_)) => "without",
                _ => unreachable!(),
            };
            let row_devices: Vec<String> = match declared {
                Native::Instances(insts) => insts.names(),
                _ => Vec::new(),
            };
            for pin_ref in pins {
                if !row_devices.iter().any(|d| d == &pin_ref.device)
                    && !placed.contacts.iter().any(|c| c.device == pin_ref.device)
                    && let Some((sub_row, sub_name)) =
                        crate::interface::intervening_subcell_for_instance(
                            layout.inputs,
                            recorder,
                            &pin_ref.device,
                        )
                {
                    let keys_hint =
                        crate::interface::subcell_site_keys_hint(layout.inputs, &sub_name, net)
                            .map(|k| format!(" with site keys {k}"))
                            .unwrap_or_default();
                    return Err(call.fail(format!(
                        "`{keyword}` names {:?}, but instance {:?} is inside private subcell \
                         `{sub_name}` placed in row `{sub_row}`: address that private cut via \
                         `only_sites`/`without_sites` on `{sub_row}`{keys_hint}",
                        pin_ref.written(),
                        pin_ref.device
                    )));
                }
            }
        }
        let cells = matches!(declared, Native::Instances(_));
        let transistor = !passive(declared) && !cells;
        if gates && !transistor {
            let hint = if cells {
                ": its cells' pins are its contacts, `contacts(row, net)`"
            } else {
                ""
            };
            return Err(call.fail(format!(
                "`{}` is a {}, which has no gates{hint}",
                placed.name,
                crate::cells::row_kind(declared)
            )));
        }
        let kinds = match (gates, transistor, cells) {
            (true, _, _) => vec![ContactKind::GATE],
            (false, _, true) => vec![ContactKind::TERMINAL, ContactKind::RAIL],
            (false, true, false) => vec![ContactKind::SD],
            (false, false, false) => vec![ContactKind::TERMINAL],
        };
        let what = match (gates, transistor, cells) {
            (true, _, _) => "gate straps",
            (false, _, true) => "pins",
            (false, true, false) => "contacts",
            (false, false, false) => "terminals",
        };
        let mut found: Vec<&placed_rust_proto::ledare::rows::Contact> = placed
            .contacts
            .iter()
            .filter(|c| {
                c.kind.as_known().is_some_and(|k| kinds.contains(&k))
                    && c.shape.as_option().is_some_and(|s| s.net == net)
            })
            .collect();
        found.sort_by_key(|c| {
            let w = c
                .shape
                .as_option()
                .and_then(|s| s.rect.as_option())
                .cloned();
            w.map_or(0, |w| i128::from(w.x0) + i128::from(w.x1))
        });
        if filter.is_some() || cells {
            let candidates: Vec<SiteCandidate<'_>> = found
                .iter()
                .enumerate()
                .map(|(index, c)| SiteCandidate {
                    index,
                    device: c.device.as_str(),
                    terminal: c.terminal.as_str(),
                    site_key: c.site_key.as_str(),
                    optional_site: c.optional_site,
                    checked_site: c.checked_site,
                })
                .collect();
            let scope = ScriptRowScope {
                row_name: &placed.name,
                half: Half::Whole,
                declared,
                module: layout.inputs.module(),
                contacts: &placed.contacts,
            };
            let selected = resolve_pin_site_filter(
                &candidates,
                net,
                filter.as_ref(),
                &scope,
                filter.is_none(),
            )
            .map_err(|msg| call.fail(msg))?;
            found = selected.into_iter().map(|idx| found[idx]).collect();
        }
        if found.is_empty() {
            // A net whose region the rows draw without a contact has none to
            // join, which the region's refusal says.
            let refusal = (!gates)
                .then(|| {
                    rows::uncontacted::refusal(&rows.rows.rows, &placed.name, net, "this join")
                })
                .flatten();
            if let Some(refusal) = refusal {
                return Err(call.fail(format!(
                    "the {what} of `{}` on {net:?} are none: {refusal}",
                    placed.name
                )));
            }
            let hint = if matches!(declared, Native::Cell(CellRow::Taps(_))) {
                format!(
                    ": a terminal of its rail's pin, `{}.rail`, joins it",
                    placed.name
                )
            } else {
                String::new()
            };
            return Err(call.fail(format!(
                "the {what} of `{}` on {net:?} are none as the rows are placed{hint}",
                placed.name
            )));
        }
        for c in &found {
            check_rectangular_contact(&call, c)?;
        }
        let entries: Vec<(String, String, bool, Option<physical_interface::Region>)> = found
            .iter()
            .map(|c| {
                (
                    c.name.clone(),
                    c.site_key.clone(),
                    c.optional_site,
                    checked_site_region_of(c),
                )
            })
            .collect();
        let set = format!("the {what} of `{}` on {net:?}", placed.name);
        let mut made = Vec::new();
        let routing = &mut recorder.routing;
        for (source, site_key, optional_site, site_region) in entries {
            if let Some(thing) = routing.contacts.get(&source) {
                made.push(thing.clone());
                continue;
            }
            // A terminal that the script made of the contact's name, at the
            // contact, its native area True or "auto", is the contact's, as
            // `Design.bundle` takes it; of a cell's pin, its native area
            // off, as a cell's pin takes no native area.
            let declared = routing.thing(&source).cloned();
            if let Some(thing) = declared {
                let fits = matches!(
                    &thing.kind,
                    Kind::Terminal(t) if t.source == source && (t.area == Area::Off) == cells
                );
                if !fits {
                    let area = if cells { "off" } else { "True or \"auto\"" };
                    return Err(call.fail(format!(
                        "the name `{source}`, which `{word}` gives the contact's terminal, by \
                         its source, is the {} of line {}: a terminal of it is the contact's \
                         where it stands at the contact with its native area {area}",
                        thing.word(),
                        call.line(&thing.place)
                    )));
                }
                routing.contacts.insert(source, thing.clone());
                made.push(thing);
                continue;
            }
            free(
                &call,
                routing,
                &source,
                &format!(", which `{word}` gives the contact's terminal, by its source,"),
            )?;
            let (net, layer, rect) = pin_of(&call, rows, &source)?;
            let terminal = Terminal {
                source: source.clone(),
                area: if transistor { Area::Auto } else { Area::Off },
                net,
                layer,
                rect,
                cell: cells,
                site_key,
                optional_site,
                site_region,
                continues: false,
            };
            let thing = routing.make(
                source.clone(),
                &call.place,
                format!("one of {set}"),
                Kind::Terminal(terminal),
            );
            routing.contacts.insert(source, thing.clone());
            made.push(thing);
        }
        if !cells {
            routing.write(&made);
        }
        made
    };
    let heap = eval.heap();
    Ok(heap.alloc(AllocList(made.iter().map(|t| handle(t, heap)))))
}

/// The kinds of things that an order places, and what they are, as a
/// refusal says it: the graph's nodes and segments, and the rows' objects,
/// a row's bound, a tap row's rail as placed and a pin's support.
pub(crate) const ORDERED: [&str; 8] = [
    "terminal",
    "junction",
    "via",
    "boundary",
    "segment",
    "bound",
    "rail_bound",
    "support",
];

/// Records an order of `items` in `direction`, which `word` states, on
/// `layers`, of their own shapes alone where `own`, named `name` or else by
/// its text, and labelled `label`, which the lowering's reasons give it,
/// or else unlabelled, which the lowering names by its name.
fn order<'v>(
    word: &str,
    direction: spatial_order::Direction,
    args: UnpackTuple<Value<'v>>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = layout_call(eval, word)?;
    let keywords = Keywords::new(kwargs);
    known_keywords(&call, word, &keywords, &["layers", "name", "own", "label"])?;
    if args.items.len() < 2 {
        return Err(call.fail(format!(
            "`{word}` orders two things or more, and is given {}",
            args.items.len()
        )));
    }
    let wanted = "a node, a segment or a rows' object, a row's bound, a tap row's rail or a \
                  pin's support, which an order places";
    let mut items: Vec<Arc<Thing>> = Vec::new();
    for (i, value) in args.items.iter().enumerate() {
        let argument = format!("thing {}", i + 1);
        let item = thing_among(&call, &argument, *value, &ORDERED, wanted)?;
        // Each once, as Stick's `left_of` and `above` name two things and
        // the lowering refuses an order of repeated objects.
        if let Some(first) = items.iter().position(|t| t.index == item.index) {
            return Err(call.fail(format!(
                "`{word}` names the {} `{}` twice, as its things {} and {}: an order places \
                 each thing once",
                item.word(),
                item.name,
                first + 1,
                i + 1
            )));
        }
        items.push(item);
    }
    let layers = match keywords.given("layers") {
        None => Vec::new(),
        Some(value) => strs(
            &call,
            "layers",
            value,
            "a list of layers' names, each a str",
        )?,
    };
    // Of its items' own shapes alone, their pads apart, as Stick's
    // expansion orders a column's run against what it passes.
    let own = match keywords.given("own") {
        None => false,
        Some(value) => bool_of(&call, "own", value)?,
    };
    // How the lowering names it in its reasons: as the script labels it,
    // as a diagram's order carries its statement's text, or else, empty,
    // by its name.
    let label = match keywords.given("label") {
        None => String::new(),
        Some(value) => {
            let wanted = "how the lowering's reasons name the order, a str of one character or \
                          more, or None for its name";
            let label = str_of(&call, "label", value, wanted)?;
            if label.is_empty() {
                return Err(call.fail(format!("`label` is \"\": {wanted}")));
            }
            label.to_string()
        }
    };
    let names: Vec<&str> = items.iter().map(|t| t.name.as_str()).collect();
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    let name = match keywords.given("name") {
        Some(value) => new_name(&call, &recorder.routing, value, "order")?,
        None => {
            let on = if layers.is_empty() {
                String::new()
            } else {
                format!(", layers = [{}]", layers.join(", "))
            };
            let on = if own { format!("{on}, own = True") } else { on };
            let text = format!("{word}({}{on})", names.join(", "));
            free(&call, &recorder.routing, &text, ", an order's by its text,")?;
            text
        }
    };
    let routing = &mut recorder.routing;
    let way = if direction == spatial_order::Direction::LEFT_TO_RIGHT {
        "left to right"
    } else {
        "from the top down"
    };
    routing.graph.orders.push(SpatialOrder {
        direction: EnumValue::from(direction),
        items: names.iter().map(|n| n.to_string()).collect(),
        name: name.clone(),
        layers,
        own,
        label,
        ..Default::default()
    });
    let own = if own { ", of their own shapes" } else { "" };
    let what = format!("the order `{name}` of {}, {way}{own}", listed(&names));
    routing.orders.push(origin(&name, &call.place, &what));
    routing.names.insert(name, call.place.clone());
    Ok(Value::new_none())
}

/// The things of `list`, the argument `argument`, each a handle.
pub(crate) fn things_in(
    call: &Call,
    argument: &str,
    value: Value,
    wanted: &str,
) -> starlark::Result<Vec<Arc<Thing>>> {
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value))));
    };
    list.content()
        .iter()
        .map(|item| {
            thing_of(*item).ok_or_else(|| {
                call.fail(format!("`{argument}` holds {}: {wanted}", described(*item)))
            })
        })
        .collect()
}

/// The two values of `value`, a tuple or a list of two.
pub(crate) fn two<'v>(value: Value<'v>) -> Option<(Value<'v>, Value<'v>)> {
    let items: Vec<Value> = match (TupleRef::from_value(value), ListRef::from_value(value)) {
        (Some(tuple), _) => tuple.content().to_vec(),
        (_, Some(list)) => list.content().to_vec(),
        _ => return None,
    };
    match items[..] {
        [a, b] => Some((a, b)),
        _ => None,
    }
}

/// The track that a landing of `bottom`, its bottom metal, the `low`-th of
/// the PDK's, stands on, from `value`, `via`'s argument `on`: two vias, a
/// tuple, one twice for a track of one, each reaching `bottom`, as the
/// lowering refuses a landing whose track's ends don't reach it; refused
/// beside `at`, where `at` is given, as the lowering refuses a landing at a
/// node.
fn landing_ends(
    call: &Call,
    value: Value,
    bottom: &str,
    low: usize,
    at: bool,
) -> starlark::Result<On> {
    let wanted = "two vias, a tuple, the ends of the track that the via lands on, one via twice \
                  for a track of one";
    if at {
        return Err(call.fail(
            "`via` is given `at` and `on`: a landing stands on a track between two of its vias, \
             at no node, so give one or the other",
        ));
    }
    let Some((first, second)) = two(value) else {
        return Err(call.fail(format!("`on` is {}: {wanted}", described(value))));
    };
    let mut ends = Vec::new();
    for end in [first, second] {
        let via = thing_among(call, "on", end, &["via"], wanted)?;
        let Kind::Via(v) = &via.kind else {
            return Err(fault(call, "a via's handle holds no via"));
        };
        let reaches = match (rank(call, &v.bottom), rank(call, &v.top)) {
            (Some(b), Some(t)) => b <= low && low <= t,
            _ => false,
        };
        if !reaches {
            return Err(call.fail(format!(
                "`on` holds the via `{}`, {} to {}, which doesn't reach {bottom}, the track's \
                 metal, the landing's bottom: the ends of a landing's track are vias on its \
                 metal",
                via.name, v.bottom, v.top
            )));
        }
        ends.push(via);
    }
    let second = ends.pop();
    match (ends.pop(), second) {
        (Some(first), Some(second)) => Ok(On::Between(first, second)),
        _ => Err(fault(call, "a landing of fewer than two ends")),
    }
}

/// The via that `access`' argument `landing`, `value`, gives `terminal`'s
/// access, whose escape on `native`, the terminal's metal, ends at it: a
/// via from that metal, which its own word made, so refused beside `layer`,
/// its top, and `cuts`, which its word states.
fn given_landing(
    call: &Call,
    keywords: &Keywords,
    value: Value,
    terminal: &Thing,
    native: &str,
) -> starlark::Result<Arc<Thing>> {
    for keyword in ["layer", "cuts"] {
        if keywords.given(keyword).is_some() {
            return Err(call.fail(format!(
                "`access` is given `landing` and `{keyword}`: a landing given is a via of its own \
                 word, which states its top and its cuts"
            )));
        }
    }
    let via = thing_among(
        call,
        "landing",
        value,
        &["via"],
        "a via, of `via(...)` or another access's `landing`, that the access's escape ends at",
    )?;
    let Kind::Via(v) = &via.kind else {
        return Err(fault(call, "a via's handle holds no via"));
    };
    if v.bottom != native {
        return Err(call.fail(format!(
            "`landing` is the via `{}`, {} to {}, and the terminal `{}` is on {native}: an \
             access's escape runs on its terminal's metal to its landing, a via from that metal",
            via.name, v.bottom, v.top, terminal.name
        )));
    }
    Ok(via)
}

/// The vias of `access`' argument `envelope`, `value`, a list, each once,
/// whose landings share the access's lane.
fn envelope_of(call: &Call, value: Value) -> starlark::Result<Vec<Arc<Thing>>> {
    let wanted = "a list of vias whose landings share the access's lane, as a collector's \
                  accesses share their track's";
    let vias = things_in(call, "envelope", value, wanted)?;
    for (i, via) in vias.iter().enumerate() {
        if !matches!(via.kind, Kind::Via(_)) {
            return Err(call.fail(format!(
                "`envelope` holds the {} `{}`: {wanted}",
                via.word(),
                via.name
            )));
        }
        if vias[..i].iter().any(|v| v.index == via.index) {
            return Err(call.fail(format!("`envelope` holds the via `{}` twice", via.name)));
        }
    }
    Ok(vias)
}

/// The routing's words.
#[starlark_module]
pub(crate) fn routing_words(builder: &mut GlobalsBuilder) {
    /// A node named `name` at the placed rows' pin `source`, its native
    /// area off, True for required or "auto" (`Design.pin`); of a cell's
    /// pin, a node of the graph once something meets it.
    fn terminal<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "terminal")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "terminal",
            &keywords,
            &["source", "native_area", "continues"],
        )?;
        let continues = match keywords.given("continues") {
            None => false,
            Some(value) => value.unpack_bool().ok_or_else(|| {
                call.fail(format!(
                    "`continues` is {}: expected True or False",
                    described(value)
                ))
            })?,
        };
        let layout = Layout::of(call.host);
        let thing = {
            let mut borrowed = layout.recorder.borrow_mut();
            let recorder = &mut *borrowed;
            let rows = rows_placed(&call, &recorder.placed, "terminal")?;
            let name = new_name(&call, &recorder.routing, name, "terminal")?;
            let source_val = required(&call, "terminal", &keywords, "source")?;
            let (source_name, site_key, optional_site, site_region) =
                if let Some(site) = PlacedSiteValue::from_value(source_val) {
                    if continues {
                        if !site.has_continuable {
                            return Err(call.fail(format!(
                                "`terminal({name:?}, ..., continues = True)`: {site} does not \
                                 offer a `continuable` strip"
                            )));
                        }
                    } else if !site.is_rectangle {
                        return Err(call.fail(format!(
                            "cannot route to nonrectangular site {site}: routing landings \
                             currently require rectangular sites"
                        )));
                    }
                    let matched = rows
                        .rows
                        .rows
                        .iter()
                        .flat_map(|r| &r.contacts)
                        .find(|c| c.name == site.contact);
                    (
                        site.contact.clone(),
                        site.site_key.clone(),
                        site.optional,
                        matched.and_then(checked_site_region_of),
                    )
                } else {
                    let s = str_of(
                        &call,
                        "source",
                        source_val,
                        "a pin of the placed rows, a str, or a placed site handle",
                    )?;
                    let is_tap_rail = rows
                        .rows
                        .rows
                        .iter()
                        .any(|r| r.rail.as_option().is_some_and(|c| c.name == s));
                    let matched = rows
                        .rows
                        .rows
                        .iter()
                        .flat_map(|r| &r.contacts)
                        .find(|c| c.name == s);
                    if is_tap_rail {
                        (s.to_string(), String::new(), false, None)
                    } else if let Some(c) = matched {
                        if continues {
                            let ok = if c.checked_site {
                                c.site_mating_ends.iter().any(|e| e.continuable)
                            } else {
                                c.kind.as_known() == Some(ContactKind::RAIL)
                            };
                            if !ok {
                                return Err(call.fail(format!(
                                    "`terminal({name:?}, ..., continues = True)`: source {s:?} \
                                     does not offer a `continuable` strip"
                                )));
                            }
                        } else {
                            check_rectangular_contact(&call, c)?;
                        }
                        (
                            s.to_string(),
                            c.site_key.clone(),
                            c.optional_site,
                            checked_site_region_of(c),
                        )
                    } else {
                        (s.to_string(), String::new(), false, None)
                    }
                };
            let source = source_name.as_str();
            let area = match keywords.given("native_area") {
                None => Area::Off,
                Some(value) if value.unpack_bool() == Some(false) => Area::Off,
                Some(value) if value.unpack_bool() == Some(true) => Area::Required,
                Some(value) if value.unpack_str() == Some("auto") => Area::Auto,
                Some(value) => {
                    return Err(call.fail(format!(
                        "`native_area` is {}: False, True or \"auto\"",
                        value.to_repr()
                    )));
                }
            };
            let (net, layer, rect) = pin_of(&call, rows, source)?;
            let cell = at_cell(rows, &recorder.rows, source);
            let what = format!("the terminal `{name}`, at the rows' pin `{source}`");
            let thing = recorder.routing.make(
                name,
                &call.place,
                what,
                Kind::Terminal(Terminal {
                    source: source.to_string(),
                    area,
                    net,
                    layer,
                    rect,
                    cell,
                    site_key,
                    optional_site,
                    site_region,
                    continues,
                }),
            );
            // A cell's pin enters the graph with what meets it, so that one
            // that `export` alone names, passing it through, is no node.
            // A terminal requesting `continues = True` is always written so
            // missing/invalid outward segments are diagnosed by lowering.
            if !cell || continues {
                recorder.routing.write(std::slice::from_ref(&thing));
            }
            thing
        };
        Ok(handle(&thing, eval.heap()))
    }

    /// The row `row`'s source and drain contacts on `net`, left to right,
    /// each a terminal named by its source; of a passive row, its
    /// terminals on `net`; of a row of cells, its cells' pins on `net`.
    fn contacts<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "contacts")?;
        contact_terminals(call, "contacts", row, net, kwargs, false, eval)
    }

    /// The row `row`'s gate straps on `net`, left to right, each a
    /// terminal named by its source.
    fn gate<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "gate")?;
        contact_terminals(call, "gate", row, net, kwargs, true, eval)
    }

    /// The row `row`'s bound, the rows' object that stands for its own
    /// layers, which orders name.
    fn bound<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "bound")?;
        no_keywords(&call, "bound", kwargs)?;
        let layout = Layout::of(call.host);
        let thing = {
            let mut borrowed = layout.recorder.borrow_mut();
            let recorder = &mut *borrowed;
            let rows = rows_placed(&call, &recorder.placed, "bound")?;
            let (placed, declared) = placed_row(&call, rows, &recorder.rows, row)?;
            let row = placed.name.clone();
            let routing = &mut recorder.routing;
            if let Some(thing) = routing.bounds.get(&row) {
                thing.clone()
            } else {
                let object = rows
                    .rows
                    .objects
                    .iter()
                    .find(|o| o.row == row && o.role.as_known() == Some(Role::BOUND));
                let Some(object) = object else {
                    return Err(call.fail(format!("the rows place `{row}` with no bound")));
                };
                let name = object.name.clone();
                free(&call, routing, &name, ", the rows' bound of the row,")?;
                let what = format!("the bound of the row `{row}`, as the rows place it");
                let thing = routing.make(
                    name,
                    &declared.place,
                    what,
                    Kind::Bound {
                        row: row.clone(),
                        role: Role::BOUND,
                    },
                );
                routing.bounds.insert(row, thing.clone());
                thing
            }
        };
        Ok(handle(&thing, eval.heap()))
    }

    /// A node named `name` on `layer`, where segments turn or branch;
    /// `reaching`, the end of one segment at nothing, which only its
    /// counterparts under an image hold.
    fn junction<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "junction")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "junction", &keywords, &["layer", "reaching"])?;
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        let name = new_name(&call, &recorder.routing, name, "junction")?;
        let (layer, _) = metal(
            &call,
            "layer",
            required(&call, "junction", &keywords, "layer")?,
        )?;
        let reaching = match keywords.given("reaching") {
            None => false,
            Some(value) => bool_of(&call, "reaching", value)?,
        };
        let what = format!("the junction `{name}` on {layer}");
        let thing =
            recorder
                .routing
                .make(name, &call.place, what, Kind::Junction { layer, reaching });
        recorder.routing.write(std::slice::from_ref(&thing));
        drop(recorder);
        Ok(handle(&thing, eval.heap()))
    }

    /// A node named `name` on `layer` at the cell's edge on `side`, for
    /// one segment to end at.
    fn boundary<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "boundary")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "boundary", &keywords, &["layer", "side"])?;
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        let name = new_name(&call, &recorder.routing, name, "boundary")?;
        let (layer, _) = metal(
            &call,
            "layer",
            required(&call, "boundary", &keywords, "layer")?,
        )?;
        let wanted = "\"top\", \"bottom\", \"left\" or \"right\", the cell's edge";
        let side = required(&call, "boundary", &keywords, "side")?;
        let word = str_of(&call, "side", side, wanted)?;
        let Some(edge) = Edge::named(word) else {
            return Err(call.fail(format!("`side` is {}: {wanted}", side.to_repr())));
        };
        let what = format!(
            "the boundary `{name}` on {layer}, at the cell's {} edge",
            edge.word()
        );
        let thing = recorder
            .routing
            .make(name, &call.place, what, Kind::Boundary { layer, edge });
        recorder.routing.write(std::slice::from_ref(&thing));
        drop(recorder);
        Ok(handle(&thing, eval.heap()))
    }

    /// A via named `name` from metal `bottom` up to `top`, standing at the
    /// node `at` where it is given, or landing on the track of `bottom`
    /// between the two vias of `on`, a tuple, one via twice for a track of
    /// one (graph.proto's `Via.on`), as Stick's expansion lands a column
    /// among the sets in its brackets; with room for two cuts along an
    /// axis where `cuts` says so.
    fn via<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "via")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "via",
            &keywords,
            &["bottom", "top", "at", "on", "cuts"],
        )?;
        let layout = Layout::of(call.host);
        let thing = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "via")?;
            let (bottom, low) = metal(
                &call,
                "bottom",
                required(&call, "via", &keywords, "bottom")?,
            )?;
            let (top, high) = metal(&call, "top", required(&call, "via", &keywords, "top")?)?;
            if high <= low {
                return Err(call.fail(format!(
                    "`bottom` is {bottom} and `top` {top}: a via rises, its top above its bottom"
                )));
            }
            let at = match keywords.given("at") {
                None => None,
                Some(value) => Some(point(&call, "at", value)?),
            };
            if let Some(at) = &at
                && let Kind::Terminal(terminal) = &at.kind
                && let Some(words) =
                    crate::feet::at_foot(&recorder.rows, "via", &at.name, &terminal.source)
            {
                return Err(call.fail(words));
            }
            let on = match keywords.given("on") {
                None => None,
                Some(value) => Some(landing_ends(&call, value, &bottom, low, at.is_some())?),
            };
            let cuts = cuts_of(&call, &keywords)?;
            let what = match (&at, &on) {
                (Some(at), _) => format!("the via `{name}`, {bottom} to {top}, at `{}`", at.name),
                (None, Some(On::Between(first, second))) if first.index == second.index => {
                    format!(
                        "the via `{name}`, {bottom} to {top}, landing on the track of `{}` alone",
                        first.name
                    )
                }
                (None, Some(On::Between(first, second))) => format!(
                    "the via `{name}`, {bottom} to {top}, landing on the track between `{}` and \
                     `{}`",
                    first.name, second.name
                ),
                _ => format!("the via `{name}`, {bottom} to {top}"),
            };
            let thing = recorder.routing.make(
                name,
                &call.place,
                what,
                Kind::Via(Via {
                    bottom,
                    top,
                    at,
                    on,
                    cuts,
                }),
            );
            recorder.routing.write(std::slice::from_ref(&thing));
            thing
        };
        state_cuts(&call, std::slice::from_ref(&thing))?;
        Ok(handle(&thing, eval.heap()))
    }

    /// A via named `name` that lands a column on `collector`'s track, from
    /// the track's metal up to `top`, anywhere along it (`Design.land`); or,
    /// where `collector` is a terminal at a cell's pin, the via up from the
    /// pin's metal to `top` at the pin, which the pin's metal holds, as
    /// Stick's expansion lands a wire on a row of cells' pin.
    fn land<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] collector: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "land")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "land", &keywords, &["top", "cuts"])?;
        let layout = Layout::of(call.host);
        if let Some(pin) = thing_of(collector).filter(|t| matches!(t.kind, Kind::Terminal(_))) {
            let thing = {
                let mut recorder = layout.recorder.borrow_mut();
                let name = new_name(&call, &recorder.routing, name, "via")?;
                let Kind::Terminal(terminal) = &pin.kind else {
                    return Err(fault(&call, "a terminal's handle holds no terminal"));
                };
                if !terminal.cell {
                    return Err(call.fail(format!(
                        "`collector` is the terminal `{}`, at the rows' pin `{}`, which is no \
                         cell's pin: `land` lands on a collector's track or a row of cells' pin, \
                         and a via at another terminal is `via(..., at = ...)`",
                        pin.name, terminal.source
                    )));
                }
                let (top, high) = metal(&call, "top", required(&call, "land", &keywords, "top")?)?;
                let low = rank(&call, &terminal.layer);
                if low.is_none_or(|low| high <= low) {
                    return Err(call.fail(format!(
                        "a landing rises from the cell's pin `{}`, on {}, to a metal above it, \
                         not {top}: a route never lands on a pin above its layer",
                        terminal.source, terminal.layer
                    )));
                }
                let cuts = cuts_of(&call, &keywords)?;
                let bottom = terminal.layer.clone();
                let what = format!(
                    "the via `{name}`, {bottom} to {top}, landing on the cell's pin `{}`",
                    terminal.source
                );
                let thing = recorder.routing.make(
                    name,
                    &call.place,
                    what,
                    Kind::Via(Via {
                        bottom,
                        top,
                        at: Some(pin.clone()),
                        on: None,
                        cuts,
                    }),
                );
                recorder.routing.write(std::slice::from_ref(&thing));
                thing
            };
            state_cuts(&call, std::slice::from_ref(&thing))?;
            return Ok(handle(&thing, eval.heap()));
        }
        let thing = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "via")?;
            let on = thing_among(
                &call,
                "collector",
                collector,
                &["collector"],
                "a collector, of `collect(...)`, whose track the via lands on",
            )?;
            let Kind::Collector(track) = &on.kind else {
                return Err(fault(&call, "a collector's handle holds no collector"));
            };
            let (top, high) = metal(&call, "top", required(&call, "land", &keywords, "top")?)?;
            let low = rank(&call, &track.layer).unwrap_or(0);
            if high <= low {
                return Err(call.fail(format!(
                    "a landing rises from the collector `{}`'s track, on {}, to a metal above \
                     it, not {top}",
                    on.name, track.layer
                )));
            }
            let cuts = cuts_of(&call, &keywords)?;
            let bottom = track.layer.clone();
            let what = format!(
                "the via `{name}`, {bottom} to {top}, landing on the collector `{}`'s track",
                on.name
            );
            let thing = recorder.routing.make(
                name,
                &call.place,
                what,
                Kind::Via(Via {
                    bottom,
                    top,
                    at: None,
                    on: Some(On::Track(on.clone())),
                    cuts,
                }),
            );
            recorder.routing.write(std::slice::from_ref(&thing));
            thing
        };
        state_cuts(&call, std::slice::from_ref(&thing))?;
        Ok(handle(&thing, eval.heap()))
    }

    /// A straight segment named `name` on `layer` from the point `start`
    /// to `end`, running `direction`, `width` nm across, 0 for its layer's
    /// least; `continues`, continuing a tap row's rail or a cell's rail pin at its start
    /// (`Design.wire`).
    fn segment<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] start: Value<'v>,
        #[starlark(require = pos)] end: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "segment")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "segment",
            &keywords,
            &["layer", "direction", "min_width", "continues"],
        )?;
        let layout = Layout::of(call.host);
        let thing = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "segment")?;
            let start = point(&call, "start", start)?;
            let end = point(&call, "end", end)?;
            let (layer, _) = metal(
                &call,
                "layer",
                required(&call, "segment", &keywords, "layer")?,
            )?;
            let way = way_of(
                &call,
                "direction",
                required(&call, "segment", &keywords, "direction")?,
                &[Way::Right, Way::Left, Way::Up, Way::Down],
                "\"right\", \"left\", \"up\" or \"down\", the way that the segment runs",
            )?;
            let width = match keywords.given("min_width") {
                None => 0,
                Some(value) => int_of(
                    &call,
                    "min_width",
                    value,
                    "the segment's minimum width, an int of nm",
                )?,
            };
            if width < 0 {
                return Err(call.fail(format!(
                    "`min_width` is {width}: a segment's minimum width is a whole number of nm \
                     from 0, 0 for its layer's least"
                )));
            }
            let continues = match keywords.given("continues") {
                None => false,
                Some(value) => bool_of(&call, "continues", value)?,
            };
            if continues {
                continued(
                    &call,
                    recorder.placed.as_ref(),
                    &recorder.routing,
                    &start,
                    &layer,
                )?;
            }
            let what = format!(
                "the segment `{name}` on {layer}, from `{}` {} to `{}`",
                start.name,
                way.word(),
                end.name
            );
            let thing = recorder.routing.make(
                name,
                &call.place,
                what,
                Kind::Segment(Segment {
                    layer,
                    start,
                    end,
                    way,
                    width,
                    continues,
                }),
            );
            recorder.routing.write(std::slice::from_ref(&thing));
            thing
        };
        Ok(handle(&thing, eval.heap()))
    }

    /// An access named `name` of `terminal`: its escape on the terminal's
    /// metal leaving it on `side`, to the via that lands it on `layer`
    /// (`Design.access`): `landing`, its via, `<name>.via`, and `escape`,
    /// its segment, `<name>.escape`. Or, given `landing`, a via made
    /// before, from the terminal's metal, its escape to that via, which
    /// another access may land on too, as Stick's expansion lands two
    /// facing gate straps on one via; and its `envelope`, the vias whose
    /// landings share its lane, where given, as a collector's accesses
    /// share their track's (graph.proto's `NativeAccess.envelope`).
    fn access<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] terminal: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "access")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "access",
            &keywords,
            &["layer", "side", "cuts", "landing", "envelope"],
        )?;
        let layout = Layout::of(call.host);
        let (thing, landing) = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "access")?;
            let terminal = terminal_of(&call, "terminal", terminal)?;
            if let Kind::Terminal(at) = &terminal.kind
                && let Some(words) =
                    crate::feet::at_foot(&recorder.rows, "access", &terminal.name, &at.source)
            {
                return Err(call.fail(words));
            }
            let native = terminal.layer().unwrap_or_default().to_string();
            let given = match keywords.given("landing") {
                None => None,
                Some(value) => Some(given_landing(&call, &keywords, value, &terminal, &native)?),
            };
            let (layer, high) = match &given {
                Some(via) => {
                    let Kind::Via(v) = &via.kind else {
                        return Err(fault(&call, "a via's handle holds no via"));
                    };
                    (v.top.clone(), rank(&call, &v.top).unwrap_or(0))
                }
                None => metal(
                    &call,
                    "layer",
                    required(&call, "access", &keywords, "layer")?,
                )?,
            };
            if rank(&call, &native).is_none_or(|low| high <= low) {
                return Err(call.fail(format!(
                    "`layer` is {layer}: an access rises from its terminal's metal, {native}, to \
                     a metal above it"
                )));
            }
            let side = way_of(
                &call,
                "side",
                required(&call, "access", &keywords, "side")?,
                &[Way::Up, Way::Down],
                SIDES,
            )?;
            let cuts = cuts_of(&call, &keywords)?;
            let envelope = match keywords.given("envelope") {
                None => Vec::new(),
                Some(value) => envelope_of(&call, value)?,
            };
            let (via, escape) = (format!("{name}.via"), format!("{name}.escape"));
            if given.is_none() {
                free(
                    &call,
                    &recorder.routing,
                    &via,
                    &format!(", the access `{name}`'s via,"),
                )?;
            }
            free(
                &call,
                &recorder.routing,
                &escape,
                &format!(", the access `{name}`'s escape,"),
            )?;
            if let Some(via) = &given {
                crate::landings::check_shared(
                    &call,
                    &recorder.routing,
                    recorder.placed.as_ref(),
                    (&name, &terminal, side),
                    via,
                )?;
            }
            let routing = &mut recorder.routing;
            let landing = match &given {
                Some(via) => via.clone(),
                None => routing.make(
                    via.clone(),
                    &call.place,
                    format!("the via `{via}`, the landing of the access `{name}`"),
                    Kind::Via(Via {
                        bottom: native.clone(),
                        top: layer.clone(),
                        at: None,
                        on: None,
                        cuts,
                    }),
                ),
            };
            let wire = routing.make(
                escape.clone(),
                &call.place,
                format!("the segment `{escape}`, the escape of the access `{name}`"),
                Kind::Segment(Segment {
                    layer: native,
                    start: terminal.clone(),
                    end: landing.clone(),
                    way: side,
                    width: 0,
                    continues: false,
                }),
            );
            let what = match &given {
                Some(via) => format!(
                    "the access `{name}` of `{}`, {} to the via `{}`",
                    terminal.name,
                    side.word(),
                    via.name
                ),
                None => format!(
                    "the access `{name}` of `{}`, {} to {layer}",
                    terminal.name,
                    side.word()
                ),
            };
            let thing = routing.make(
                name,
                &call.place,
                what,
                Kind::Access(Access {
                    terminal,
                    landing: landing.clone(),
                    escape: wire,
                    side,
                    envelope,
                }),
            );
            routing.write(std::slice::from_ref(&thing));
            // A landing given is a via of its own word, which stated its
            // cuts.
            (thing, given.is_none().then_some(landing))
        };
        state_cuts(&call, landing.as_slice())?;
        Ok(handle(&thing, eval.heap()))
    }

    /// A reach named `name` of `terminal` onto `landing`, the via that
    /// another terminal's access lands on, which faces it from another row:
    /// its escape on the terminal's metal leaving it on `side` to its turn,
    /// a junction, and the piece from the turn along the track to the via,
    /// which runs towards the other terminal, as the rows place the two:
    /// `turn`, `<name>.turn`, `escape`, `<name>.escape`, and `piece`,
    /// `<name>.piece`; and `<name>.group`, the copper group (graph.proto's
    /// `CopperGroup`) of the two escapes, the piece and the via with the
    /// turn's cover (things.rs, `copper_group`), which the lowering draws
    /// as one conductor once it proves it one, as the construction
    /// catalogue's reaches join two rows' joins too far apart across for one
    /// via and too near for two.
    fn reach<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] terminal: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "reach")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "reach", &keywords, &["landing", "side"])?;
        let layout = Layout::of(call.host);
        let thing = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "reach")?;
            let terminal = terminal_of(&call, "terminal", terminal)?;
            let Kind::Terminal(at) = &terminal.kind else {
                return Err(fault(&call, "a terminal's handle holds no terminal"));
            };
            if let Some(words) =
                crate::feet::at_foot(&recorder.rows, "reach", &terminal.name, &at.source)
            {
                return Err(call.fail(words));
            }
            let native = at.layer.clone();
            let landing = thing_among(
                &call,
                "landing",
                required(&call, "reach", &keywords, "landing")?,
                &["via"],
                "a via, another terminal's access's `landing`, that the reach's piece ends at",
            )?;
            let Kind::Via(v) = &landing.kind else {
                return Err(fault(&call, "a via's handle holds no via"));
            };
            if v.bottom != native {
                return Err(call.fail(format!(
                    "`landing` is the via `{}`, {} to {}, and the terminal `{}` is on {native}: a \
                     reach's escape and piece run on its terminal's metal to its landing, a via \
                     from that metal",
                    landing.name, v.bottom, v.top, terminal.name
                )));
            }
            if v.at.is_some() || v.on.is_some() {
                return Err(call.fail(format!(
                    "`landing` is the via `{}`, which stands at a node or on a track: a reach \
                     lands on an access's own via, at its terminal's escape's end",
                    landing.name
                )));
            }
            let side = way_of(
                &call,
                "side",
                required(&call, "reach", &keywords, "side")?,
                &[Way::Up, Way::Down],
                SIDES,
            )?;
            let parts = ["turn", "escape", "piece", "group"].map(|part| format!("{name}.{part}"));
            for (part, word) in parts
                .iter()
                .zip(["turn", "escape", "piece", "copper group"])
            {
                free(
                    &call,
                    &recorder.routing,
                    part,
                    &format!(", the reach `{name}`'s {word},"),
                )?;
            }
            let kept = crate::landings::check_reach(
                &call,
                &recorder.routing,
                recorder.placed.as_ref(),
                (&name, &terminal, side),
                &landing,
            )?;
            // Along the track towards the other terminal, by the middles of
            // the two windows as the rows place them.
            let Kind::Access(access) = &kept.kind else {
                return Err(fault(&call, "an access's thing holds no access"));
            };
            let Kind::Terminal(other) = &access.terminal.kind else {
                return Err(fault(&call, "an access's terminal holds no terminal"));
            };
            let middle = |r: &Rect| i128::from(r.x0) + i128::from(r.x1);
            let way = match middle(&other.rect).cmp(&middle(&at.rect)) {
                std::cmp::Ordering::Greater => Way::Right,
                std::cmp::Ordering::Less => Way::Left,
                std::cmp::Ordering::Equal => {
                    return Err(call.fail(format!(
                        "the windows of `{}` and `{}` stand at one x, so the reach `{name}` has no \
                         way along the track: two terminals whose windows overlap share their via \
                         by `access(..., landing = ...)`",
                        terminal.name, access.terminal.name
                    )));
                }
            };
            let [turn, escape, piece, _] = parts;
            let routing = &mut recorder.routing;
            let turn = routing.make(
                turn.clone(),
                &call.place,
                format!(
                    "the junction `{turn}` on {native}, the turn of the reach `{name}`, whose \
                     cover joins its escape, its piece and the via's pad in its copper group"
                ),
                Kind::Junction {
                    layer: native.clone(),
                    reaching: false,
                },
            );
            let escape = routing.make(
                escape.clone(),
                &call.place,
                format!("the segment `{escape}`, the escape of the reach `{name}`"),
                Kind::Segment(Segment {
                    layer: native.clone(),
                    start: terminal.clone(),
                    end: turn.clone(),
                    way: side,
                    width: 0,
                    continues: false,
                }),
            );
            let piece = routing.make(
                piece.clone(),
                &call.place,
                format!(
                    "the segment `{piece}`, the piece of the reach `{name}` along the track to \
                     the via `{}`",
                    landing.name
                ),
                Kind::Segment(Segment {
                    layer: native.clone(),
                    start: turn.clone(),
                    end: landing.clone(),
                    way,
                    width: 0,
                    continues: false,
                }),
            );
            let what = format!(
                "the reach `{name}` of `{}`, {} and {} to the via `{}`",
                terminal.name,
                side.word(),
                way.word(),
                landing.name
            );
            let thing = routing.make(
                name,
                &call.place,
                what,
                Kind::Reach(Reach {
                    terminal,
                    landing,
                    turn,
                    escape,
                    piece,
                    side,
                    kept,
                }),
            );
            routing.write(std::slice::from_ref(&thing));
            thing
        };
        Ok(handle(&thing, eval.heap()))
    }

    /// A collector named `name` of `terminals`, in their order, on one
    /// track of `layer`, each escaping to it on `side`, or on its own side
    /// where `side` gives one for each; its spine at the terminal `spine`,
    /// or between the two neighbouring terminals of a pair, rising to
    /// `spine_layer` (`Design.collect`): `taps`, `spine`, `accesses` and
    /// `buses`.
    fn collect<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] terminals: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "collect")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "collect",
            &keywords,
            &["layer", "side", "spine", "spine_layer", "cuts"],
        )?;
        let layout = Layout::of(call.host);
        let (thing, vias) = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "collector")?;
            let wanted = "a list of terminals, each of `contacts(...)`, `gate(...)` or \
                          `terminal(...)`, in the order of the track";
            let contacts = things_in(&call, "terminals", terminals, wanted)?;
            if contacts.is_empty() {
                return Err(call.fail(format!("`terminals` holds none: {wanted}")));
            }
            for (i, contact) in contacts.iter().enumerate() {
                if !matches!(contact.kind, Kind::Terminal(_)) {
                    return Err(call.fail(format!(
                        "`terminals` holds the {} `{}`: {wanted}",
                        contact.word(),
                        contact.name
                    )));
                }
                if contacts[..i].iter().any(|c| c.index == contact.index) {
                    return Err(call.fail(format!(
                        "`terminals` holds the terminal `{}` twice",
                        contact.name
                    )));
                }
                if let Kind::Terminal(at) = &contact.kind
                    && let Some(words) =
                        crate::feet::at_foot(&recorder.rows, "collect", &contact.name, &at.source)
                {
                    return Err(call.fail(words));
                }
            }
            let native = contacts[0].layer().unwrap_or_default().to_string();
            if let Some(other) = contacts.iter().find(|c| c.layer() != Some(native.as_str())) {
                return Err(call.fail(format!(
                    "`terminals` holds terminals on {native} and {}: a collector's terminals \
                     escape from one metal",
                    other.layer().unwrap_or_default()
                )));
            }
            let (layer, track) = metal(
                &call,
                "layer",
                required(&call, "collect", &keywords, "layer")?,
            )?;
            let low = rank(&call, &native);
            let sides = match required(&call, "collect", &keywords, "side")? {
                side if side.unpack_str().is_some() => {
                    vec![way_of(&call, "side", side, &[Way::Up, Way::Down], SIDES)?; contacts.len()]
                }
                side => {
                    let wanted = "\"up\" or \"down\", the side that the terminals' escapes leave \
                                  them on, or a list of one for each terminal";
                    let given = strs(&call, "side", side, wanted)?;
                    if given.len() != contacts.len() {
                        return Err(call.fail(format!(
                            "`side` holds {} sides for {} terminals: one side, or one for each \
                             terminal",
                            given.len(),
                            contacts.len()
                        )));
                    }
                    let mut sides = Vec::new();
                    for word in &given {
                        match Way::named(word).filter(|w| matches!(w, Way::Up | Way::Down)) {
                            Some(way) => sides.push(way),
                            None => {
                                return Err(call.fail(format!("`side` holds {word:?}: {wanted}")));
                            }
                        }
                    }
                    sides
                }
            };
            let spine = keywords.given("spine");
            let spine_layer = keywords.given("spine_layer");
            if spine.is_some() != spine_layer.is_some() {
                return Err(call.fail(
                    "`spine` and `spine_layer` are given together, or neither: a spine rises to \
                     its layer",
                ));
            }
            let spine_layer = match spine_layer {
                Some(value) => Some(metal(&call, "spine_layer", value)?),
                None => None,
            };
            if low.is_none_or(|low| track <= low)
                || spine_layer.as_ref().is_some_and(|(_, s)| *s <= track)
            {
                let spine = match &spine_layer {
                    Some((s, _)) => format!(" and its spine's, {s}"),
                    None => String::new(),
                };
                return Err(call.fail(format!(
                    "a collector's metals rise, its terminals', {native}, its track's, \
                     {layer}{spine}"
                )));
            }
            // The spine's contact, or the gap between two neighbours.
            let (at_contact, gap) = match spine {
                None => (None, None),
                Some(value) => match two(value) {
                    Some((a, b)) => {
                        let a = terminal_of(&call, "spine", a)?;
                        let b = terminal_of(&call, "spine", b)?;
                        let neighbours = contacts
                            .windows(2)
                            .any(|w| w[0].index == a.index && w[1].index == b.index);
                        if !neighbours {
                            return Err(call.fail(format!(
                                "`spine` is the gap between `{}` and `{}`, which aren't \
                                 neighbours of `terminals` in its order",
                                a.name, b.name
                            )));
                        }
                        (None, Some(b.index))
                    }
                    None => {
                        let at = terminal_of(&call, "spine", value)?;
                        if !contacts.iter().any(|c| c.index == at.index) {
                            return Err(call.fail(format!(
                                "`spine` is the terminal `{}`, which `terminals` doesn't hold",
                                at.name
                            )));
                        }
                        (Some(at.index), None)
                    }
                },
            };
            let cuts = cuts_of(&call, &keywords)?;
            let routing = &mut recorder.routing;
            let mut names = vec![];
            for i in 0..contacts.len() {
                names.push((format!("{name}.via{i}"), "via"));
                names.push((format!("{name}.escape{i}"), "escape"));
                names.push((format!("{name}.access{i}"), "access"));
            }
            for i in 0..contacts.len() + usize::from(gap.is_some()) - 1 {
                names.push((format!("{name}.bus{i}"), "bus"));
            }
            if gap.is_some() {
                names.push((format!("{name}.spine"), "spine"));
            }
            for (part, word) in &names {
                free(
                    &call,
                    routing,
                    part,
                    &format!(", the collector `{name}`'s {word},"),
                )?;
            }
            let collector = format!("the collector `{name}`");
            let mut points: Vec<Arc<Thing>> = Vec::new();
            let mut taps = Vec::new();
            let mut escapes = Vec::new();
            let mut spine_via = None;
            let mut gap_at = None;
            for (i, contact) in contacts.iter().enumerate() {
                if gap == Some(contact.index) {
                    let Some((spine_name, _)) = spine_layer.clone() else {
                        return Err(fault(&call, "a spine's gap without its layer"));
                    };
                    let via = routing.make(
                        format!("{name}.spine"),
                        &call.place,
                        format!(
                            "the via `{name}.spine`, the spine of {collector} between its \
                             contacts {} and {i}",
                            i - 1
                        ),
                        Kind::Via(Via {
                            bottom: layer.clone(),
                            top: spine_name,
                            at: None,
                            on: None,
                            cuts,
                        }),
                    );
                    gap_at = Some(i);
                    points.push(via.clone());
                    spine_via = Some(via);
                }
                let top = match (&spine_layer, at_contact == Some(contact.index)) {
                    (Some((s, _)), true) => s.clone(),
                    _ => layer.clone(),
                };
                let spine_words = if at_contact == Some(contact.index) {
                    ", its spine"
                } else {
                    ""
                };
                let via = routing.make(
                    format!("{name}.via{i}"),
                    &call.place,
                    format!("the via `{name}.via{i}`, at contact {i} of {collector}{spine_words}"),
                    Kind::Via(Via {
                        bottom: native.clone(),
                        top,
                        at: None,
                        on: None,
                        cuts,
                    }),
                );
                let escape = routing.make(
                    format!("{name}.escape{i}"),
                    &call.place,
                    format!(
                        "the segment `{name}.escape{i}`, the escape of contact {i} of {collector}"
                    ),
                    Kind::Segment(Segment {
                        layer: native.clone(),
                        start: contact.clone(),
                        end: via.clone(),
                        way: sides[i],
                        width: 0,
                        continues: false,
                    }),
                );
                if at_contact == Some(contact.index) {
                    spine_via = Some(via.clone());
                }
                points.push(via.clone());
                taps.push(via);
                escapes.push(escape);
            }
            let mut accesses = Vec::new();
            for (i, contact) in contacts.iter().enumerate() {
                accesses.push(routing.make(
                    format!("{name}.access{i}"),
                    &call.place,
                    format!("the access `{name}.access{i}`, of contact {i} of {collector}"),
                    Kind::Access(Access {
                        terminal: contact.clone(),
                        landing: taps[i].clone(),
                        escape: escapes[i].clone(),
                        side: sides[i],
                        envelope: points.clone(),
                    }),
                ));
            }
            let mut buses = Vec::new();
            for (i, pair) in points.windows(2).enumerate() {
                buses.push(routing.make(
                    format!("{name}.bus{i}"),
                    &call.place,
                    format!(
                        "the segment `{name}.bus{i}`, {collector}'s track from `{}` to `{}`",
                        pair[0].name, pair[1].name
                    ),
                    Kind::Segment(Segment {
                        layer: layer.clone(),
                        start: pair[0].clone(),
                        end: pair[1].clone(),
                        way: Way::Right,
                        width: 0,
                        continues: false,
                    }),
                ));
            }
            let mut members: Vec<Arc<Thing>> = Vec::new();
            for (i, access) in accesses.iter().enumerate() {
                if gap_at == Some(i) {
                    members.extend(spine_via.clone());
                }
                members.push(access.clone());
            }
            members.extend(buses.iter().cloned());
            let Some(spine) = spine_via.or_else(|| points.last().cloned()) else {
                return Err(fault(&call, "a collector of no vias"));
            };
            let what = format!("{collector} of {} terminals on {layer}", contacts.len());
            let thing = routing.make(
                name,
                &call.place,
                what,
                Kind::Collector(Collector {
                    contacts,
                    layer,
                    members,
                    spine,
                    taps,
                    accesses,
                    buses,
                }),
            );
            routing.write(std::slice::from_ref(&thing));
            (thing, points)
        };
        state_cuts(&call, &vias)?;
        Ok(handle(&thing, eval.heap()))
    }

    /// Makes the segment or the terminal `thing` a pin of the port `net`;
    /// with `run`, a segment's whole straight run (`Design.export`); with
    /// `parts`, segments and terminals that make one pin with the segment
    /// `thing`, the rectangle that they cover (`Export.parts`), as a tap
    /// row's rail and the segments that continue it to the cell's edges are
    /// one pin; not a cell's pin, its child's metal, which no pin of the
    /// block's covers. A
    /// terminal at a cell's pin is passed through: the drawing draws a copy
    /// of the pin's metal, pinned as the port, as Stick's `pass_through`
    /// passes a row of cells' pins (`Expanded.passed`). A subcell's exports
    /// are its pins, which its cut's check holds to its part's ports once
    /// its function has run, the port of a cell's pin that it passes among
    /// them (plan.rs).
    fn export<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(require = pos)] thing: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "export")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "export", &keywords, &["run", "parts"])?;
        let net = str_of(&call, "net", net, "a port's net, a str")?;
        // A net that the schematic hasn't, before whether it is a port, as
        // Stick's front end holds a pin's net.
        if let Some(wrong) = Layout::of(call.host).inputs.net_problem(net) {
            return Err(call.fail(wrong));
        }
        let at = thing_among(
            &call,
            "thing",
            thing,
            &["segment", "terminal"],
            "a segment or a terminal, the port's pin",
        )?;
        let run = match keywords.given("run") {
            None => false,
            Some(value) => bool_of(&call, "run", value)?,
        };
        if run && matches!(at.kind, Kind::Terminal(_)) {
            return Err(call.fail(format!(
                "`run` exports the whole straight run that a segment is in, and `{}` is a \
                 terminal",
                at.name
            )));
        }
        // The pin's other members, which with the segment make one pin: each
        // a segment or a terminal, once, which the lowering holds to a rail
        // and its continuations or to one straight run as it reads the graph.
        let mut parts: Vec<Arc<Thing>> = Vec::new();
        if let Some(value) = keywords.given("parts") {
            let wanted = "a list of segments and terminals, which with the segment make one pin";
            if run {
                return Err(call
                    .fail("`run` and `parts` are each a pin of several pieces: give one of them"));
            }
            if !matches!(at.kind, Kind::Segment(_)) {
                return Err(call.fail(format!(
                    "`parts` makes one pin with a segment, and `{}` is a {}",
                    at.name,
                    at.word()
                )));
            }
            for (i, part) in things_in(&call, "parts", value, wanted)?
                .into_iter()
                .enumerate()
            {
                if !matches!(part.kind, Kind::Segment(_) | Kind::Terminal(_)) {
                    return Err(call.fail(format!(
                        "`parts` holds the {} `{}`: {wanted}",
                        part.word(),
                        part.name
                    )));
                }
                // A cell's pin is its child's metal, which no pin of the
                // parent's covers: the drawing refuses a pin over it, so a
                // piece that continues a cell's rail is a pin of its own, as
                // a diagram's wire pins each such piece.
                if let Kind::Terminal(t) = &part.kind
                    && t.cell
                {
                    return Err(call.fail(format!(
                        "`parts` names `{}`, at the cell's pin `{}`, which is its child's metal, \
                         which no pin of the block's covers: export each piece that continues \
                         a cell's rail as a pin of its own, `export(net, piece)`",
                        part.name, t.source
                    )));
                }
                if part.index == at.index || parts.iter().any(|p| p.index == part.index) {
                    return Err(call.fail(format!(
                        "`parts` names `{}` twice, as its part {} or as the pin's segment: each \
                         piece of a pin once",
                        part.name,
                        i + 1
                    )));
                }
                parts.push(part);
            }
            if parts.is_empty() {
                return Err(call.fail(format!("`parts` holds none: {wanted}, one or more")));
            }
        }
        let layout = Layout::of(call.host);
        layout
            .recorder
            .borrow_mut()
            .exports
            .push((net.to_string(), call.place.clone()));
        if let Kind::Terminal(terminal) = &at.kind
            && terminal.cell
        {
            // A subcell's pins are its part's ports, which its cut's check
            // holds its exports to once its function has run (plan.rs), as
            // they are the nets that cross its cut, its block's ports or not.
            let module = layout.inputs.module();
            if !layout.subcell && !module.ports.iter().any(|port| port.name == net) {
                return Err(call.fail(format!(
                    "`net` is {net:?}, which is no port of {}: a cell's pin passed through is a \
                     pin of the block's port",
                    module.name
                )));
            }
            if terminal.net != net {
                return Err(call.fail(format!(
                    "`thing` is the cell's pin `{}`, on {:?}, and `net` is {net:?}: a cell's pin \
                     passed through is a pin of its own net's port",
                    terminal.source, terminal.net
                )));
            }
            let mut recorder = layout.recorder.borrow_mut();
            if let Some(first) = recorder.passed_at.get(&terminal.source) {
                return Err(call.fail(format!(
                    "`export` passes the cell's pin `{}` twice, first at line {}",
                    terminal.source,
                    call.line(first)
                )));
            }
            recorder
                .passed_at
                .insert(terminal.source.clone(), call.place.clone());
            recorder.exported.insert(at.index);
            match recorder.passed.iter_mut().find(|p| p.port == net) {
                Some(passed) => passed.contacts.push(terminal.source.clone()),
                None => recorder.passed.push(PassedPin {
                    port: net.to_string(),
                    contacts: vec![terminal.source.clone()],
                    ..Default::default()
                }),
            }
            return Ok(Value::new_none());
        }
        let mut recorder = layout.recorder.borrow_mut();
        // A terminal among the parts, a cell's pin among them, enters the
        // graph with the export, which names it.
        recorder.routing.write(&parts);
        recorder.routing.graph.exports.push(Export {
            net: net.to_string(),
            segment: at.name.clone(),
            run,
            parts: parts.iter().map(|p| p.name.clone()).collect(),
            ..Default::default()
        });
        Ok(Value::new_none())
    }

    /// Orders `things`, two or more, left to right, on `layers` where it
    /// names any, of their own shapes alone, their pads apart, where `own`;
    /// named `name`, or else by its text, and labelled `label` where given.
    fn left_of<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        order(
            "left_of",
            spatial_order::Direction::LEFT_TO_RIGHT,
            args,
            kwargs,
            eval,
        )
    }

    /// Orders `things`, two or more, from the top down, on `layers` where
    /// it names any, of their own shapes alone, their pads apart, where
    /// `own`; named `name`, or else by its text, and labelled `label` where
    /// given.
    fn above<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        order(
            "above",
            spatial_order::Direction::TOP_TO_BOTTOM,
            args,
            kwargs,
            eval,
        )
    }

    /// `a` and `b`, each a via, a junction, a terminal or a segment along
    /// the axis that it holds, held at most `length` nm apart along `along`,
    /// "x", left and right, as Stick's `most_gap` holds two columns' centre
    /// lines, or "y", up and down, as it holds two joins: the graph's
    /// distance (graph.proto's `Distance`), named and labelled by its text;
    /// `length` None states nothing.
    fn most_gap<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(require = pos)] length: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        most_gap(a, b, length, kwargs, eval)
    }
}

/// What a distance along x holds by its point, as a refusal says it.
const HELD: &str = "a via, a junction, a terminal or a vertical segment, which a distance holds by \
                    its x";

/// What a distance along y holds by its point, as a refusal says it.
const HELD_Y: &str = "a via, a junction, a terminal or a horizontal segment, which a distance \
                      along y holds by its y";

/// What `most_gap`'s `along` takes, as a refusal says it.
const ALONG: &str = "the axis along which the two stand at most `length` nm apart, \"x\", left and \
                     right, or \"y\", up and down";

/// The thing of the argument `argument` of a `most_gap` along `axis`, which
/// a distance holds by its point: a via, a junction or a terminal, or a
/// segment whose two ends share the coordinate that it holds, along x one
/// that runs up or down, along y one that runs left or right; not a
/// boundary, whose point stands at the cell's edge, nor a segment the other
/// way, whose two ends span it (`proofs::distances_checked`).
fn held(call: &Call, argument: &str, value: Value, axis: Axis) -> starlark::Result<Arc<Thing>> {
    let kinds = ["via", "junction", "terminal", "segment"];
    let wanted = match axis {
        Axis::X => HELD,
        Axis::Y => HELD_Y,
    };
    let thing = thing_among(call, argument, value, &kinds, wanted)?;
    if let Kind::Segment(s) = &thing.kind {
        let across = matches!(s.way, Way::Left | Way::Right);
        if across == (axis == Axis::X) {
            return Err(call.fail(format!(
                "`{argument}` is the segment `{}`, which runs {}, its two ends spanning {}: \
                 {wanted}",
                thing.name,
                s.way.word(),
                axis.word()
            )));
        }
    }
    Ok(thing)
}

/// The axis that `most_gap`'s `along` names, x where it is left out.
fn along(call: &Call, keywords: &Keywords) -> starlark::Result<Axis> {
    let Some(value) = keywords.given("along") else {
        return Ok(Axis::X);
    };
    match str_of(call, "along", value, ALONG)? {
        "x" => Ok(Axis::X),
        "y" => Ok(Axis::Y),
        _ => Err(call.fail(format!("`along` is {}: {ALONG}", value.to_repr()))),
    }
}

/// `most_gap(a, b, length, along = "x")`: the graph's distance between `a`
/// and `b`, along `along`, as Stick's expansion writes it
/// (expansion/orders.rs, `distances`), along x of two columns and along y
/// of two joins, `across_y` set along y; named and labelled by the call's
/// text, `most_gap("<a>", "<b>", <length>)`, the names quoted, and along y
/// `, along = "y"` after the length; refused where `along` is no axis, the
/// two are one thing, or `length` is under 0, as Stick's front end refuses
/// them, and stating nothing, its things unread, where `length` is None. A
/// segment runs straight, so the column that Stick's expansion refuses, one
/// that a continued rail parts into runs, has no counterpart here.
fn most_gap<'v>(
    a: Value<'v>,
    b: Value<'v>,
    length: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = layout_call(eval, "most_gap")?;
    let keywords = Keywords::new(kwargs);
    known_keywords(&call, "most_gap", &keywords, &["along"])?;
    let axis = along(&call, &keywords)?;
    // One of no length doesn't exist in the variant, whatever it names, as
    // Stick's front end drops it before it reads its columns.
    if length.is_none() {
        return Ok(Value::new_none());
    }
    let first = held(&call, "a", a, axis)?;
    let second = held(&call, "b", b, axis)?;
    if first.index == second.index {
        return Err(call.fail(format!(
            "`most_gap` names the {} `{}` twice, where it bounds the distance between two things",
            first.word(),
            first.name
        )));
    }
    let most = int_of(
        &call,
        "length",
        length,
        "the most that the two stand apart, an int of nm, or None for none in the variant",
    )?;
    if most < 0 {
        return Err(call.fail(format!(
            "`length` is {most} nm: a distance is at least 0 nm"
        )));
    }
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    // Each name quoted, so that no two pairs of names write one text, and
    // the axis written where it is y, so that no distance along x writes
    // the text of one along y.
    let along_y = if axis == Axis::Y {
        ", along = \"y\""
    } else {
        ""
    };
    let name = format!(
        "most_gap({:?}, {:?}, {most}{along_y})",
        first.name, second.name
    );
    free(
        &call,
        &recorder.routing,
        &name,
        ", a distance's by its text,",
    )?;
    let routing = &mut recorder.routing;
    routing.graph.distances.push(Distance {
        name: name.clone(),
        first: first.name.clone(),
        second: second.name.clone(),
        most,
        label: name.clone(),
        across_y: axis == Axis::Y,
        ..Default::default()
    });
    let apart = if axis == Axis::Y { " up and down" } else { "" };
    let what = format!(
        "the bound of {} and {} at most {most} nm apart{apart}, as the statement writes it",
        first.name, second.name
    );
    routing.distances.push(origin(&name, &call.place, &what));
    routing.names.insert(name, call.place.clone());
    Ok(Value::new_none())
}

/// Refuses `continues` of a segment on `layer` from `start` where a
/// segment that continues a rail starts there already, as the lowering
/// continues a rail one way from each point; and unless `start` is a
/// terminal at a tap row's rail of `placed`, or at a cell's
/// rail pin on `layer` (a row of cells' contact of the kind `RAIL`, a pin
/// that spans its cell from edge to edge, as Stick's expansion continues
/// one), or the end of a segment of `routing` that continues one on
/// `layer`.
fn continued(
    call: &Call,
    placed: Option<&Placed>,
    routing: &Routing,
    start: &Thing,
    layer: &str,
) -> starlark::Result<()> {
    // One continuation from each point, as the lowering holds it: each end
    // of a rail is a node of its own, as Stick's expansion makes them.
    let earlier = routing.things.iter().find(
        |t| matches!(&t.kind, Kind::Segment(s) if s.continues && s.start.index == start.index),
    );
    if let Some(earlier) = earlier {
        let hint = match &start.kind {
            Kind::Terminal(t) => format!(
                ": give each end of the rail a terminal of its own, `terminal(\"<name>\", source \
                 = \"{}\")`, and start each continuation at one",
                t.source
            ),
            _ => String::new(),
        };
        return Err(call.fail(format!(
            "the {} `{}` starts `{}` already, of line {}, which continues the rail: a rail is \
             continued one way from each point{hint}",
            start.word(),
            start.name,
            earlier.name,
            call.line(&earlier.place)
        )));
    }
    if let (Kind::Terminal(t), Some(placed)) = (&start.kind, placed) {
        let rail = placed
            .rows
            .rows
            .iter()
            .any(|r| r.rail.as_option().is_some_and(|rail| rail.name == t.source));
        if rail {
            return Ok(());
        }
        let cell_rail = placed
            .rows
            .rows
            .iter()
            .flat_map(|r| &r.contacts)
            .any(|c| c.name == t.source && c.kind.as_known() == Some(ContactKind::RAIL));
        if t.cell && cell_rail {
            if t.layer != layer {
                return Err(call.fail(format!(
                    "`continues` continues on {layer} the cell's rail pin `{}`, on {}: a rail is \
                     continued on its own layer",
                    t.source, t.layer
                )));
            }
            return Ok(());
        }
    }
    let before = routing.things.iter().find_map(|t| match &t.kind {
        Kind::Segment(s) if s.continues && s.end.index == start.index => Some(s),
        _ => None,
    });
    match before {
        Some(s) if s.layer == layer => Ok(()),
        Some(s) => Err(call.fail(format!(
            "`continues` continues on {layer} a segment that continues a rail on {}: a rail is \
             continued on its own layer",
            s.layer
        ))),
        None => Err(call.fail(format!(
            "`continues` continues a tap row's rail or a cell's rail pin: the segment starts at \
             a terminal of a rail's pin, or at the end of a segment that continues one, which \
             the {} `{}` isn't",
            start.word(),
            start.name
        ))),
    }
}

#[cfg(test)]
#[path = "routing_tests.rs"]
mod tests;
