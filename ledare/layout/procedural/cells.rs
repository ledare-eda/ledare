// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows of cells' words, as `#[starlark_module]` functions
//! (proposals/done/stick_hierarchy.md, "Phase 3"; procedural_layouts.md, "Rows
//! of cells" and "Subcells"): `cells` and `cell`, Stick's rows of cells, of
//! the schematic's instances, each placed as the cell that its block's own
//! layout drew, and of the calls of the script's functions that `subcell`
//! gives, each placed as the cell that its function drew; and, before
//! `place_rows`, the statements that speak of rows of cells alone, `meet`
//! and `line_up` of two sets of pins that `contact_set` gives, of a row or
//! of a half that `left` and `right` give, and `exclude_fill`. Each writes
//! what Stick's expansion writes of a diagram's (declarations.proto's
//! `Instances`, `Meet`, `LineUp`, `PinSet` and `FillGroup`), and refuses at
//! its call what Stick's front end refuses of it there, of the schematic
//! and the rows declared; what needs the rows as `place_rows` lists them, a
//! meet's rows' places and their gap, and a line-up's rows' frame, stands
//! at the statement, found at `place_rows` (rows.rs), as a gap's does.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::Instance;
use circuit_rust_proto::ledare::module::Body;
use procedural_host::{
    Call, Calling, Defined, Function, Given as Argument, Host, Keywords, PLAIN, Plain,
    ReferenceValue, bind, bool_of, described, function_of, known_keywords, nearest, no_keywords,
    reference_of, str_of, strs,
};
use reference_kinds::{Kind as Reference, Reach, Wanted};
use rows::declarations::{self as declared, Half, Instances, PinFilter, PinRef, Pins};
use rows::native::Native;
use rows::text::Value as Given;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::UnpackTuple;

use crate::calls::{Called, MOST, is_name};
use crate::host::{Layout, Mode, PROGRAM};
use crate::interface::SiteRefValue;
use crate::recorder::{FillStated, LineUpStated, MeetStated};
use crate::references::name_of;
use crate::rows::{
    before_placement, declare, new_row_name, refused, row_before_placement, row_named, source,
    turns,
};
use crate::values::{HalfValue, PinSetValue, SubcellValue, pin_set_text};
use crate::words::int_of;

/// The instances of the block's module, the schematic's, in its order.
fn instances<'a>(call: &Call<'a, '_>) -> &'a [Instance] {
    match &Layout::of(call.host).inputs.module().body {
        Some(Body::Netlist(netlist)) => &netlist.instances,
        _ => &[],
    }
}

/// What kind of row `row` is, as a refusal names it.
pub(crate) fn row_kind(row: &Native) -> &'static str {
    use rows::declarations::CellRow;
    match row {
        Native::Resistors(_) => "row of resistors",
        Native::Capacitors(_) => "row of a capacitor",
        Native::CapacitorUnits(_) => "row of capacitor units",
        Native::Diodes(_) => "row of a diode",
        Native::Cell(CellRow::Taps(_)) => "row of taps",
        Native::Cell(CellRow::Transistors(_)) => "row of transistors",
        Native::Instances(_) => "row of cells",
        Native::Other(_) => "row",
    }
}

/// The row of cells named `name`, the argument `argument`, that a row's word
/// declared, with the line of its word's call and the subcells among its
/// cells, by their cuts' names; or the call's failure, naming the nearest,
/// or the row's kind where it is no row of cells, which `does` says what
/// the word does with it.
fn cells_row(
    call: &Call,
    argument: &str,
    name: &str,
    does: &str,
) -> starlark::Result<(Instances, u32, Vec<String>)> {
    let recorder = Layout::of(call.host).recorder.borrow();
    let Some(row) = recorder.row(name) else {
        let hint = match nearest(name, recorder.rows.iter().map(|r| r.name.as_str())) {
            Some(near) => format!(": the nearest is `{near}`"),
            None => ": declare it with `cell(...)` or `cells(...)` first".to_string(),
        };
        return Err(call.fail(format!(
            "`{argument}` is {name:?}, which no row's word declares{hint}"
        )));
    };
    match &row.row {
        Native::Instances(cells) => Ok((
            cells.clone(),
            call.line(&row.place),
            row.subcells.iter().map(|s| s.name.clone()).collect(),
        )),
        other => Err(call.fail(format!(
            "`{name}` is a {} and no row of cells: {does}",
            row_kind(other)
        ))),
    }
}

/// What one row argument to `exclude_fill` contributes: a row of cells'
/// instances (left to right), or a passive row's own name.
enum FillRow {
    Cells(Vec<String>),
    Passive(String),
}

/// What the row named `name`, the argument `argument`, contributes to
/// `exclude_fill`: a row of cells' instances, left to right, or a passive
/// row's name (a row of resistors, of a capacitor or of capacitor units);
/// or the call's failure, naming the nearest, or the row's kind where it is
/// neither.
fn fill_row(call: &Call, argument: &str, name: &str) -> starlark::Result<FillRow> {
    let passive = {
        let recorder = Layout::of(call.host).recorder.borrow();
        recorder.row(name).is_some_and(|row| {
            matches!(
                &row.row,
                Native::Resistors(_) | Native::Capacitors(_) | Native::CapacitorUnits(_)
            )
        })
    };
    if passive {
        return Ok(FillRow::Passive(name.to_string()));
    }
    let (cells, _, _) = cells_row(
        call,
        argument,
        name,
        "`exclude_fill` merges the fill exclusions of rows of cells, resistors, capacitors or \
         capacitor units",
    )?;
    Ok(FillRow::Cells(cells.names()))
}

/// What a row of cells' pattern is, as a refusal says it.
const PATTERN: &str = "a row of cells' instances, a str, as \"X1 | X2\", or a list of the row's \
                       cells, each an instance, `part(\"X1\")`, or a subcell's call, \
                       `subcell(name, ...)`, `\"|\"` the axis of a row of instances";

/// What `subcell`'s function is, as a refusal says it.
const FUNCTION: &str = "a function that the script's top level defines, `def name(...):`, which \
                        the host calls with the arguments that `subcell` is given";

/// The function of the script's own that `value` is, of the word that
/// `call` makes, its argument `argument`, by its `def` (`Defined`): one
/// that the script's top level defines by a `def` of its own, told from
/// the host's words and the rest by its identity
/// (`procedural_host::function_of`), never by its name alone; but not
/// `layout()`, the block's own program. Anything else is refused at the
/// call, saying that the argument is to be `wanted`.
fn own_function<'v>(
    call: &Call,
    argument: &str,
    value: Value<'v>,
    wanted: &str,
    eval: &Evaluator<'v, '_, '_>,
) -> starlark::Result<Defined> {
    match function_of(eval, value) {
        Function::Own(Defined { name, .. }) if name == PROGRAM => Err(call.fail(format!(
            "`{argument}` is `{PROGRAM}`, the block's own program, which the host calls: a row \
             of cells places a subcell, another function of the script's top level, `def \
             name():`"
        ))),
        Function::Own(defined) => Ok(defined),
        Function::Word(word) => Err(call.fail(format!(
            "`{argument}` is `{word}`, a word of the host's or a function of Starlark's, and no \
             function of the script's own: {wanted}"
        ))),
        Function::Lambda => Err(call.fail(format!(
            "`{argument}` is a lambda, which names no subcell: {wanted}"
        ))),
        Function::Other(name) => Err(call.fail(format!(
            "`{argument}` is the function `{name}`, which no `def` of the script's top level \
             defines alone, as a function defined within another or one whose name the top \
             level binds otherwise too: a subcell is a function of the top level, `def \
             {name}():`, which the host calls alone"
        ))),
        Function::None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
    }
}

/// A cell that a script selects, of a row or of the placed rows: a direct
/// child of the block's, `part("X1")`, or a subcell's bound call.
pub(crate) enum Cell {
    /// An instance of the schematic's, by its name.
    Part(String),
    /// A subcell's call.
    Subcell(Called),
}

impl Cell {
    /// The name that the rows place it under, the instance's or its cut's.
    pub fn name(&self) -> &str {
        match self {
            Cell::Part(name) => name,
            Cell::Subcell(called) => &called.name,
        }
    }
}

/// The cell that `value`, `what` of the word that `call` makes, selects. A
/// function of the script's own is refused with the call to write, as a
/// call of it and the function itself would be two names of one cell.
pub(crate) fn cell_of<'v>(call: &Call, what: &str, value: Value<'v>) -> starlark::Result<Cell> {
    if let Some(given) = SubcellValue::from_value(value) {
        return Ok(Cell::Subcell(given.0.clone()));
    }
    // Starlark writes a function that a script defines by its file and its
    // name, and a word of the host's by its name alone.
    let shown = value.to_str();
    if value.get_type() == "function"
        && let Some((_, name)) = shown.rsplit_once('.')
        && name != "lambda"
    {
        return Err(call.fail(format!(
            "{what} takes a subcell's call, and is given its function: write `subcell({name})`, \
             with the arguments that it takes"
        )));
    }
    let wanted = Wanted {
        what,
        kinds: &[Reference::Part],
        reach: Reach::Local,
    };
    if ReferenceValue::from_value(value).is_none() && value.unpack_str().is_none() {
        return Err(call.fail(format!(
            "{what} is {}: a child of the block, `part(\"X1\")`, or a subcell's call, \
             `subcell(name, ...)`",
            described(value)
        )));
    }
    Ok(Cell::Part(reference_of(call, value, wanted)?.name.clone()))
}

/// The name of the cell that `value`, `what` of a row of cells' word, names.
fn cell_name(call: &Call, what: &str, value: Value) -> starlark::Result<String> {
    Ok(cell_of(call, what, value)?.name().to_string())
}

/// Holds the subcell's call `called`, where the run draws, to be one of
/// those whose parts and cells its cut is given (`Inputs::with_subcells`).
fn given_cell(call: &Call, called: &Called) -> starlark::Result<()> {
    let layout = Layout::of(call.host);
    if layout.mode == Mode::Draw && layout.inputs.subcell(&called.name).is_none() {
        return Err(call.fail(format!(
            "the subcell `{}`'s part and cell aren't given: a layout's subcells are drawn \
             before it, the deepest first, each given to its placer, its part and its cell \
             (script_layout's `--callee`, or the block's own layout's `--subcells` and \
             `--subcell-cells`), once the plan has found their parts (`--plan`)",
            called.name
        )));
    }
    Ok(())
}

/// Refuses a second row of cells of the cut that places the subcell's call
/// `called`, as a call is placed once; the plan refuses a second in
/// another cut.
fn placed_once(call: &Call, called: &Called) -> starlark::Result<()> {
    let recorder = Layout::of(call.host).recorder.borrow();
    let before = recorder
        .rows
        .iter()
        .find(|row| row.subcells.iter().any(|s| s.name == called.name));
    match before {
        Some(row) => Err(call.fail(format!(
            "the subcell `{}` is placed by the row of cells `{}` of line {} too: a subcell is \
             placed once, alone in its row of cells",
            called.name,
            row.name,
            call.line(&row.place)
        ))),
        None => Ok(()),
    }
}

/// The call of the function `value`, by its `def`, `defined`, with
/// `positional` and `named`, the arguments that `subcell` is given, each a
/// plain value, as Starlark binds them to its parameters, in their
/// binding's form, so that calls that bind the same values to the same
/// parameters are one, an argument of its parameter's default's value
/// among them (`procedural_host::Bound`), and named after it
/// ([`crate::calls::cut_name`]); refused at the call where an argument is
/// no plain value, is given by a name that is no name as Starlark reads
/// one, or no parameter takes it, where the function's parameters don't fit
/// the call, or where its name is too long.
fn subcell_call<'v>(
    call: &Call,
    value: Value<'v>,
    defined: &Defined,
    positional: &[Value<'v>],
    named: &[(String, Value<'v>)],
) -> starlark::Result<Called> {
    let function = &defined.name;
    let plain = |argument: String, value: Value| {
        Plain::of(value).map_err(|what| {
            call.fail(format!(
                "`subcell`'s {argument} is {what}: the host gives a call's arguments to its \
                 function again in the subcell's own run, each {PLAIN}"
            ))
        })
    };
    let mut given: Vec<Plain> = Vec::with_capacity(positional.len());
    for (k, value) in positional.iter().enumerate() {
        given.push(plain(
            format!("argument {} after `{function}`", k + 1),
            *value,
        )?);
    }
    let mut by_name: Vec<(String, Plain)> = Vec::with_capacity(named.len());
    for (name, value) in named {
        if !is_name(name) {
            return Err(call.fail(format!(
                "`subcell` gives an argument by the name {name:?}, which is no name as Starlark \
                 reads one: each keyword of a call of `{function}` is a name, of letters, digits \
                 and `_`, which its cut's name writes as `keyword=value`"
            )));
        }
        by_name.push((name.clone(), plain(format!("`{name}`"), *value)?));
    }
    let names: Vec<&str> = by_name.iter().map(|(name, _)| name.as_str()).collect();
    let signature = format!(
        "{function}({})",
        defined.parameters.as_deref().unwrap_or_default()
    );
    // An argument of its parameter's default's value binds as one left
    // out, as Starlark gives the default: compared by the text that a
    // script writes of each, where that text is the value exactly and the
    // value is shared with no one, an immutable scalar or a tuple of them,
    // its floats written without an exponent (`Plain::is_its_text`); a
    // list, which a default would alias, and a rounded float are kept.
    let defaults = procedural_host::defaults(value);
    let at_default = |parameter: &str, at: Argument| {
        let (argument, plain) = match at {
            Argument::Position(k) => (positional[k], &given[k]),
            Argument::Name(k) => (named[k].1, &by_name[k].1),
        };
        plain.is_its_text() && defaults.get(parameter) == Some(&argument.to_repr())
    };
    let bound = bind(&defined.signature, given.len(), &names, &at_default).map_err(|words| {
        call.fail(format!(
            "this call of `{function}` doesn't fit its parameters, `{signature}`: it {words}"
        ))
    })?;
    let (positional, named) = bound.arguments(&given, &by_name);
    let called = Called::new(Calling {
        function: function.clone(),
        positional,
        named,
    });
    if called.name.len() > MOST {
        return Err(call.fail(format!(
            "this call's cut is named `{}`, {} characters, where a cut's name holds {MOST} at \
             most, as it names a directory of the build's and the subcell in each diagnostic: \
             give `{function}` shorter arguments, as an index that it reads its values by",
            called.name,
            called.name.len()
        )));
    }
    Ok(called)
}

/// A row of cells' cells as its list names them ([`listed`]): its left
/// half's, or its whole row's, by their names; its right half's, where it
/// has an axis; and the calls of the subcells among them.
type Listed = (Vec<String>, Option<Vec<String>>, Vec<Called>);

/// The cells of a row that `items`, a row of cells' list, names, left to
/// right, `"|"` among them once for a mirrored row's axis: the left half's,
/// or the whole row's, the right half's, where it has an axis, by their
/// names, an instance's its own and a subcell's its cut's, and the calls of
/// the subcells among them. Refused at the call: an empty list, an item
/// that is no cell, a str that is no one name, a second `"|"`, a call that
/// stands in the list twice, and a subcell in a list with an axis, as a
/// mirrored row's halves are each other's images, each two cells at
/// mirrored places one cell, which two calls never are, each a cut and a
/// cell of its own.
fn listed(call: &Call, items: &[Value]) -> starlark::Result<Listed> {
    if items.is_empty() {
        return Err(call.fail(format!("`pattern` is an empty list: {PATTERN}")));
    }
    let mut left: Vec<String> = Vec::new();
    let mut right: Option<Vec<String>> = None;
    let mut calls: Vec<Called> = Vec::new();
    for (k, item) in items.iter().enumerate() {
        let argument = format!("`pattern`'s item {}", k + 1);
        let name = match item.unpack_str() {
            Some("|") if right.is_some() => {
                return Err(call.fail(format!(
                    "{argument} is a second `\"|\"`: a row of cells has one axis, between its \
                     halves"
                )));
            }
            Some("|") => {
                right = Some(Vec::new());
                continue;
            }
            _ => match cell_of(call, &argument, *item)? {
                Cell::Part(name) => name,
                Cell::Subcell(called) => {
                    given_cell(call, &called)?;
                    if calls.iter().any(|c| c.name == called.name) {
                        return Err(call.fail(format!(
                            "the subcell `{}` stands in this row of cells twice: a subcell is \
                             placed once",
                            called.name
                        )));
                    }
                    let name = called.name.clone();
                    calls.push(called);
                    name
                }
            },
        };
        match &mut right {
            Some(half) => half.push(name),
            None => left.push(name),
        }
    }
    if let (Some(_), Some(called)) = (&right, calls.first()) {
        return Err(call.fail(format!(
            "`pattern` places the subcell `{}` in a row with an axis, `\"|\"`: a mirrored row's \
             halves are each other's images, each two cells at mirrored places one cell, and \
             each call of a subcell is a cut and a cell of its own, placed once, so a subcell \
             stands in a row without one; `mirrored` mirrors its cell there",
            called.name
        )));
    }
    Ok((left, right, calls))
}

/// `row`'s instances in `half`, left to right: the whole row's, or a
/// mirrored row's half's.
fn of_half(row: &Instances, half: Half) -> Vec<String> {
    match half {
        Half::Whole => row.names(),
        Half::Left => row.left.clone(),
        Half::Right => row.right.clone().unwrap_or_default(),
    }
}

/// How a refusal names `row` or its `half`: `` `arrays` ``,
/// ``the left half of `arrays` ``.
fn whose_half(row: &str, half: Half) -> String {
    match half {
        Half::Whole => format!("`{row}`"),
        Half::Left => format!("the left half of `{row}`"),
        Half::Right => format!("the right half of `{row}`"),
    }
}

/// The part and the pin that `name`, a pin's, names, `X1` and `vss` of
/// `X1.vss`.
pub(crate) fn part_and_pin(name: &str) -> (String, String) {
    let (part, pin) = name.rsplit_once('.').unwrap_or((name, ""));
    (part.to_string(), pin.to_string())
}

/// One entry of `only` or `without`: a pin, `pin("X1.vss")`, or one of its
/// sites, `site(pin("X1.vss"), key = "left")`.
pub(crate) fn parse_pin_or_site_entry(
    call: &Call,
    keyword: &'static str,
    item: Value<'_>,
) -> starlark::Result<PinRef> {
    if let Some(sr) = SiteRefValue::from_value(item) {
        let Some(site) = &sr.site else {
            let pin = Reference::Pin.written(&format!("{}.{}", sr.device, sr.terminal));
            return Err(call.fail(format!(
                "`{keyword}` holds `site({pin})` without a `key`: write `{pin}` for the pin's \
                 default sites, or `site({pin}, key = ...)` for one of its named sites"
            )));
        };
        return Ok(PinRef {
            device: sr.device.clone(),
            terminal: sr.terminal.clone(),
            site: Some(site.clone()),
        });
    }
    let name = name_of(
        call,
        &format!("a member of `{keyword}`"),
        item,
        Reference::Pin,
    )?;
    let (device, terminal) = part_and_pin(&name);
    Ok(PinRef {
        device,
        terminal,
        site: None,
    })
}

/// Parses `only_sites = [...]` or `without_sites = [...]` into a canonically
/// sorted [`PinFilter`].
pub(crate) fn parse_site_keys_filter(
    call: &Call,
    keyword: &'static str,
    value: Value<'_>,
) -> starlark::Result<PinFilter> {
    let items = strs(
        call,
        keyword,
        value,
        "a non-empty list of site names, each a str",
    )?;
    if items.is_empty() {
        return Err(call.fail(format!("`{keyword}` is empty: name one or more site names")));
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for s in &items {
        if s.is_empty() || !file_format::is_identifier(s) {
            return Err(call.fail(format!(
                "`{keyword}` holds {s:?}, which is not a valid site name identifier"
            )));
        }
        if !seen.insert(s.as_str()) {
            return Err(call.fail(format!(
                "`{keyword}` names site {s:?} twice: name each site once"
            )));
        }
    }
    let mut sorted = items;
    sorted.sort();
    Ok(if keyword == "only_sites" {
        PinFilter::OnlySites(sorted)
    } else {
        PinFilter::WithoutSites(sorted)
    })
}

/// Parses and validates `only = [...]` or `without = [...]` on `contact_set`
/// against `row`'s instances in `half` and their schematic connections on
/// `net`, returning a canonically sorted [`PinFilter`].
#[allow(clippy::too_many_arguments)]
fn parse_pin_filter(
    call: &Call,
    row: &str,
    cells: &Instances,
    half: Half,
    net: &str,
    subcells: &[String],
    keyword: &'static str,
    value: Value<'_>,
) -> starlark::Result<PinFilter> {
    if !subcells.is_empty() {
        let site_hint = {
            let layout = Layout::of(call.host);
            let mut keys = Vec::new();
            for sub in subcells {
                if let Some(sc) = layout.inputs.subcell(sub)
                    && let Some(iface) = sc.interface.as_option()
                    && let Some(port) = iface.ports.iter().find(|p| p.name == net)
                {
                    for site in &port.sites {
                        if !site.key.is_empty() {
                            keys.push(format!("{:?}", site.key));
                        }
                    }
                }
            }
            if keys.is_empty() {
                String::new()
            } else {
                format!(" (available site keys on {net:?}: {})", keys.join(", "))
            }
        };
        return Err(call.fail(format!(
            "`{row}` places subcells: `{keyword}` selects schematic instances' pins, on a row \
             of instances alone; use `only_sites` or `without_sites` on \
             `{row}` instead{site_hint}"
        )));
    }
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!(
            "`{keyword}` is {}: a non-empty list of pins, `pin(\"X1.vss\")`, and of their named \
             sites, `site(pin(\"X1.vss\"), key = \"left\")`",
            described(value)
        )));
    };
    if list.content().is_empty() {
        return Err(call.fail(format!(
            "`{keyword}` is empty: name one or more pins, `pin(\"X1.vss\")`"
        )));
    }
    let names = of_half(cells, half);
    let all_names = cells.names();
    let all = instances(call);
    let whose = whose_half(row, half);
    let mut parsed: Vec<PinRef> = Vec::with_capacity(list.content().len());
    let mut seen: BTreeSet<PinRef> = BTreeSet::new();
    for item in list.content() {
        let pin_ref = parse_pin_or_site_entry(call, keyword, *item)?;
        if !seen.insert(pin_ref.clone()) {
            return Err(call.fail(format!(
                "`{keyword}` names {} twice: name each pin once",
                pin_ref.code()
            )));
        }
        if !names.iter().any(|n| n == &pin_ref.device) {
            let hint = if half != Half::Whole && all_names.iter().any(|n| n == &pin_ref.device) {
                " (it stands in the other half)".to_string()
            } else {
                let layout = Layout::of(call.host);
                let recorder = layout.recorder.borrow();
                if let Some((sub_row, sub_name)) =
                    crate::interface::intervening_subcell_for_instance(
                        layout.inputs,
                        &recorder,
                        &pin_ref.device,
                    )
                {
                    let keys_hint =
                        crate::interface::subcell_site_keys_hint(layout.inputs, &sub_name, net)
                            .map(|k| format!(" with site keys {k}"))
                            .unwrap_or_default();
                    format!(
                        " (instance {:?} is inside private subcell `{sub_name}` placed in row \
                         `{sub_row}`; address that private cut via `only_sites`/`without_sites` on \
                         `{sub_row}`{keys_hint})",
                        pin_ref.device
                    )
                } else {
                    String::new()
                }
            };
            return Err(call.fail(format!(
                "`{keyword}` names {}, but `{}` is not in {whose}{hint}",
                pin_ref.code(),
                pin_ref.device
            )));
        }
        let Some(inst) = all.iter().find(|i| i.name == pin_ref.device) else {
            return Err(call.fail(format!(
                "`{keyword}` names {}, but `{}` is no instance of the schematic",
                pin_ref.code(),
                pin_ref.device
            )));
        };
        let Some(conn) = inst.connections.iter().find(|c| c.port == pin_ref.terminal) else {
            return Err(call.fail(format!(
                "`{keyword}` names {}, but `{}` has no port {:?}",
                pin_ref.code(),
                pin_ref.device,
                pin_ref.terminal
            )));
        };
        if conn.net != net {
            return Err(call.fail(format!(
                "`{keyword}` names {}, whose net is {:?}, not {net:?}",
                pin_ref.code(),
                conn.net
            )));
        }
        parsed.push(pin_ref);
    }
    parsed.sort();
    let uses_sites = parsed.iter().any(|p| p.site.is_some());
    let filter = if keyword == "only" {
        PinFilter::Only(parsed)
    } else {
        if !uses_sites {
            let remaining = all
                .iter()
                .filter(|i| names.iter().any(|n| n == &i.name))
                .flat_map(|i| {
                    i.connections
                        .iter()
                        .filter(|c| c.net == net)
                        .map(|c| (i.name.as_str(), c.port.as_str()))
                })
                .any(|(dev, port)| !parsed.iter().any(|p| p.device == dev && p.terminal == port));
            if !remaining {
                return Err(call.fail(format!(
                    "`without` leaves no pin of {net:?} in {whose}: every pin of {net:?} is \
                     excluded"
                )));
            }
        }
        PinFilter::Without(parsed)
    };
    Ok(filter)
}

/// Declares the row of cells `row`, `name`, of a call of `word`, whose cells
/// are the schematic's instances and the subcells of `calls`, each placed by
/// no row before it, as Stick's front end holds a diagram's.
fn place_cells<'v>(
    call: Call,
    word: &'static str,
    name: String,
    row: Instances,
    calls: Vec<Called>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    declared::check_instances(&row)
        .map_err(|wrong| refused(&call, &declared::instances_repr(&row), wrong))?;
    for called in &calls {
        placed_once(&call, called)?;
    }
    let all = instances(&call);
    let others = (row.names().into_iter()).filter(|n| !calls.iter().any(|c| c.name == *n));
    for instance in others {
        if !all.iter().any(|i| i.name == instance) {
            let top = &Layout::of(call.host).inputs.module().name;
            let hint = match nearest(&instance, all.iter().map(|i| i.name.as_str())) {
                Some(near) => format!(": the nearest is `{near}`"),
                None => String::new(),
            };
            return Err(call.fail(format!(
                "`{instance}` is no instance of {top}, the schematic's module, which a row \
                 of cells places{hint}"
            )));
        }
        let recorder = Layout::of(call.host).recorder.borrow();
        let before = recorder.rows.iter().find(
            |row| matches!(&row.row, Native::Instances(cells) if cells.names().contains(&instance)),
        );
        if let Some(row) = before {
            return Err(call.fail(format!(
                "`{instance}` stands in the row of cells `{}` of line {}: a row of cells \
                 places each instance, and an instance stands in one row",
                row.name,
                call.line(&row.place)
            )));
        }
    }
    let value = declare(call, word, name, Native::Instances(row), None, eval)?;
    if !calls.is_empty() {
        let layout = Layout::of(Host::of(eval));
        if let Some(row) = layout.recorder.borrow_mut().rows.last_mut() {
            row.subcells = calls;
        }
    }
    Ok(value)
}

/// How two sets of pins on a row of cells overlap: none, identical sets,
/// sharing a named instance pin (the first in sorted order), or overlapping
/// sets on a row of subcells.
enum SetOverlap {
    None,
    Same,
    Pin(String),
    Subcell,
}

/// Checks whether two sets of pins on a row of cells share any pin.
fn sets_overlap(call: &Call, a: &Pins, b: &Pins) -> SetOverlap {
    if a == b {
        return SetOverlap::Same;
    }
    if a.row != b.row || a.net != b.net {
        return SetOverlap::None;
    }
    if a.half != b.half && a.half != Half::Whole && b.half != Half::Whole {
        return SetOverlap::None;
    }
    let uses_sites = |f: &PinFilter| match f {
        PinFilter::Only(list) | PinFilter::Without(list) => list.iter().any(|p| p.site.is_some()),
        PinFilter::OnlySites(_) | PinFilter::WithoutSites(_) => true,
    };
    if a.filter.as_ref().is_some_and(uses_sites) || b.filter.as_ref().is_some_and(uses_sites) {
        return SetOverlap::None;
    }
    let Ok((cells, _, subcells)) = cells_row(call, "row", &a.row, "") else {
        return SetOverlap::Subcell;
    };
    if !subcells.is_empty() {
        return SetOverlap::Subcell;
    }
    let a_names = of_half(&cells, a.half);
    let b_names = of_half(&cells, b.half);
    let all = instances(call);
    let selected = |names: &[String], filter: &Option<PinFilter>| -> BTreeSet<(&str, &str)> {
        let mut pins = BTreeSet::new();
        for inst in all {
            if !names.iter().any(|n| n == &inst.name) {
                continue;
            }
            for conn in &inst.connections {
                if conn.net == a.net
                    && filter
                        .as_ref()
                        .is_none_or(|f| f.matches(&inst.name, &conn.port))
                {
                    pins.insert((inst.name.as_str(), conn.port.as_str()));
                }
            }
        }
        pins
    };
    let a_pins = selected(&a_names, &a.filter);
    let b_pins = selected(&b_names, &b.filter);
    match a_pins.intersection(&b_pins).next() {
        Some((device, port)) => SetOverlap::Pin(format!("{device}.{port}")),
        None => SetOverlap::None,
    }
}

/// The rows of cells' words.
#[starlark_module]
pub(crate) fn cells_words(builder: &mut GlobalsBuilder) {
    /// A row of cells named `name`, the schematic's instances of `pattern`,
    /// left to right, `|` its axis where it is mirrored, each placed as the
    /// cell that its block's own layout drew: those of `mirrored` mirrored
    /// left to right about their cells' own y axes, then those of `turned`
    /// turned counterclockwise, as Stick's `cells` says. Or, where `pattern`
    /// is a list, the row's cells left to right, each an instance or a
    /// subcell's call, `"|"` among them for the axis of a row of instances,
    /// as a subcell stands in no row with one: a subcell stands among other
    /// cells where it has no axis of its own and draws no member of a pair of
    /// the schematic's, which the plan holds (crate `cuts`,
    /// `Tree::among_refused`) and the rows' placement too.
    fn cells<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "cells")?;
        row_before_placement(&call, "cells")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "cells", &keywords, &["mirrored", "turned"])?;
        let name = new_row_name(&call, name)?;
        let named = Given::Str(name.clone());
        // Its cells, and the calls of the subcells among them.
        let (left, right, calls) = if let Some(text) = pattern.unpack_str() {
            let (left, right) = declared::instances(text)
                .map_err(|wrong| refused(&call, &declared::instances_call(text, &named), wrong))?;
            (left, right, Vec::new())
        } else if let Some(list) = ListRef::from_value(pattern) {
            listed(&call, list.content())?
        } else {
            let one = ReferenceValue::from_value(pattern)
                .is_some_and(|given| given.reference.kind == Reference::Part)
                || SubcellValue::from_value(pattern).is_some();
            let hint = if one {
                format!("; one cell alone is `cell({name:?}, ...)`")
            } else {
                String::new()
            };
            return Err(call.fail(format!(
                "`pattern` is {}: {PATTERN}{hint}",
                described(pattern)
            )));
        };
        let mirrored = match keywords.given("mirrored") {
            None => Vec::new(),
            Some(value) => {
                let Some(list) = ListRef::from_value(value) else {
                    return Err(call.fail(format!(
                        "`mirrored` is {}: a list of the row's cells mirrored left to right",
                        described(value)
                    )));
                };
                (list.content().iter())
                    .map(|item| cell_name(&call, "a member of `cells`'s `mirrored`", *item))
                    .collect::<starlark::Result<_>>()?
            }
        };
        let turned = match keywords.given("turned") {
            None => Vec::new(),
            Some(value) => turns(&call, "cells", value, &cell_name)?,
        };
        for (instance, angle) in &turned {
            declared::check_turn(instance, *angle)
                .map_err(|wrong| call.fail(format!("`cells`' `turned` {wrong}")))?;
        }
        let found = Instances {
            left,
            right,
            name: named,
            mirrored,
            turned,
            source: Some(source(&call)),
        };
        place_cells(call, "cells", name, found, calls, eval)
    }

    /// A row named `name` of one cell alone, `child`, a direct child of the
    /// block's, `part("X1")`, or a subcell's call: mirrored left to right
    /// about its own y axis where `mirrored` is True, then turned
    /// counterclockwise by `turned`, 0, 90, 180 or 270, as Stick's `cell`
    /// says.
    fn cell<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] child: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "cell")?;
        row_before_placement(&call, "cell")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "cell", &keywords, &["mirrored", "turned"])?;
        let name = new_row_name(&call, name)?;
        let child = cell_of(&call, "`cell`'s `child`", child)?;
        let mirrored = match keywords.given("mirrored") {
            None => false,
            Some(value) => bool_of(&call, "mirrored", value)?,
        };
        let turned = match keywords.given("turned") {
            None => 0,
            Some(value) => int_of(
                &call,
                "turned",
                value,
                "the cell's counterclockwise turn, an int, 0, 90, 180 or 270",
            )?,
        };
        let cell = child.name().to_string();
        if turned != 0 && declared::check_turn(&cell, turned).is_err() {
            return Err(call.fail(format!(
                "`cell`'s `turned` is 0, 90, 180 or 270, not {turned}"
            )));
        }
        let found = Instances {
            left: vec![cell.clone()],
            right: None,
            name: Given::Str(name.clone()),
            mirrored: if mirrored {
                vec![cell.clone()]
            } else {
                Vec::new()
            },
            turned: if turned == 0 {
                Vec::new()
            } else {
                vec![(cell, turned)]
            },
            source: Some(source(&call)),
        };
        let calls = match child {
            Cell::Part(_) => Vec::new(),
            Cell::Subcell(called) => {
                given_cell(&call, &called)?;
                vec![called]
            }
        };
        place_cells(call, "cell", name, found, calls, eval)
    }

    /// A subcell's call: `function`, a function that the script's top
    /// level defines by a `def` of its own, bound to `args` by position and
    /// `kwargs` by name, plain values, which Starlark's rules bind to its
    /// parameters, checked here; a row of cells places it (`cell("row",
    /// subcell(fn, ...))`), a cut of its own, which the host draws by
    /// calling `function` with them again, named after it, `slice(1)`, its
    /// value's `name` (procedural_layouts.md, "Subcells").
    fn subcell<'v>(
        #[starlark(require = pos)] function: Value<'v>,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "subcell")?;
        let defined = own_function(&call, "function", function, FUNCTION, eval)?;
        let named: Vec<(String, Value<'v>)> = (kwargs.iter())
            .map(|(name, value)| (name.unpack_str().unwrap_or_default().to_string(), value))
            .collect();
        let called = subcell_call(&call, function, &defined, &args.items, &named)?;
        Ok(eval.heap().alloc(SubcellValue(called)))
    }

    /// The left half of the mirrored row `row`, which `contact_set`
    /// takes.
    fn left<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "left")?;
        no_keywords(&call, "left", kwargs)?;
        let row = row_named(&call, "row", row, "a mirrored row of cells")?;
        Ok(eval.heap().alloc(HalfValue {
            row,
            half: Half::Left,
        }))
    }

    /// The right half of the mirrored row `row`, which `contact_set`
    /// takes.
    fn right<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "right")?;
        no_keywords(&call, "right", kwargs)?;
        let row = row_named(&call, "row", row, "a mirrored row of cells")?;
        Ok(eval.heap().alloc(HalfValue {
            row,
            half: Half::Right,
        }))
    }

    /// The pins on `net` of the cells of the row of cells `row`, or
    /// of a half of a mirrored one, `left(row)` or `right(row)`,
    /// optionally narrowed by `only = [...]` or `without = [...]`, which
    /// `meet` and `line_up` take (Stick's `contact_set`).
    fn contact_set<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "contact_set")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "contact_set",
            &keywords,
            &["only", "without", "only_sites", "without_sites"],
        )?;
        let only = keywords.given("only");
        let without = keywords.given("without");
        let only_sites = keywords.given("only_sites");
        let without_sites = keywords.given("without_sites");
        let given_count = usize::from(only.is_some())
            + usize::from(without.is_some())
            + usize::from(only_sites.is_some())
            + usize::from(without_sites.is_some());
        if given_count > 1 {
            if only.is_some()
                && without.is_some()
                && only_sites.is_none()
                && without_sites.is_none()
            {
                return Err(call.fail(
                    "`contact_set` takes `only` or `without`, not both: name either the pins to \
                     keep or the pins to leave out",
                ));
            }
            return Err(call.fail(
                "`contact_set` takes at most one of `only`, `without`, `only_sites`, or \
                 `without_sites`",
            ));
        }
        let (name, half) = match HalfValue::from_value(row) {
            Some(given) => (given.row.clone(), given.half),
            None => {
                let wanted = "a row of cells, or a half of a mirrored one, `left(row)` or \
                              `right(row)`";
                (row_named(&call, "row", row, wanted)?, Half::Whole)
            }
        };
        let net = name_of(&call, "`contact_set`'s `net`", net, Reference::Net)?;
        let (cells, _, subcells) = cells_row(
            &call,
            "row",
            &name,
            "a set of pins is the pins of a row of cells' cells",
        )?;
        if half != Half::Whole && cells.right.is_none() {
            return Err(call.fail(format!(
                "`{name}` has no halves, as its pattern {:?} has no `|`",
                cells.left.join(" ")
            )));
        }
        // A cell of the set's that joins the net, each by its own: an
        // instance through the schematic's connections, as Stick's front
        // end reads a row of cells' sets, whether a pin of it stands where
        // the set needs it being the rows' placement's to find; a subcell by
        // its part's ports, which a plan, finding the parts from the block's
        // layout down, doesn't know yet as it runs its placer.
        let names = of_half(&cells, half);
        let layout = Layout::of(call.host);
        let joins = names.iter().any(|cell| {
            if !subcells.contains(cell) {
                return instances(&call)
                    .iter()
                    .any(|i| i.name == *cell && i.connections.iter().any(|c| c.net == net));
            }
            layout.mode == Mode::Plan
                || (layout.inputs.subcell(cell))
                    .and_then(|s| s.part.as_option())
                    .is_some_and(|part| part.ports.contains(&net))
        });
        if !joins {
            let whose = whose_half(&name, half);
            let among: Vec<&String> = names.iter().filter(|n| subcells.contains(n)).collect();
            let why = match among.as_slice() {
                [] => "none of its instances joins it".to_string(),
                [subcell] if names.len() == 1 => format!(
                    "the subcell `{subcell}`'s pins are its part's ports, the nets that cross its \
                     cut, and {net:?} is none of them"
                ),
                _ => format!(
                    "none of its cells joins it, an instance's pins being of the nets that the \
                     schematic joins it to and a subcell's its part's ports, the nets that cross \
                     its cut, and {net:?} is none of them"
                ),
            };
            return Err(call.fail(format!("{whose} has no pin of {net:?}: {why}")));
        }
        let filter = match (only, without, only_sites, without_sites) {
            (Some(value), None, None, None) => Some(parse_pin_filter(
                &call, &name, &cells, half, &net, &subcells, "only", value,
            )?),
            (None, Some(value), None, None) => Some(parse_pin_filter(
                &call, &name, &cells, half, &net, &subcells, "without", value,
            )?),
            (None, None, Some(value), None) => {
                Some(parse_site_keys_filter(&call, "only_sites", value)?)
            }
            (None, None, None, Some(value)) => {
                Some(parse_site_keys_filter(&call, "without_sites", value)?)
            }
            (None, None, None, None) => None,
            _ => unreachable!("checked above"),
        };
        Ok(eval.heap().alloc(PinSetValue {
            row: name,
            half,
            net,
            filter,
        }))
    }

    /// Two sets of pins, of neighbouring rows of cells, that stand at one
    /// place across and join by touching (Stick's `meet`): `a` of the row
    /// above, `b` of the row below, whose cells the rows' placement moves
    /// across so that each of `b`'s pins stands under one of `a`'s; stated
    /// before `place_rows`, which places the meets stated before it, each
    /// where `exact_gap` pins its rows' gap at 0.
    fn meet<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "meet")?;
        before_placement(
            &call,
            "meet",
            "states how two rows of cells stand, which the rows are placed by",
            "state",
        )?;
        no_keywords(&call, "meet", kwargs)?;
        let wanted = "a set of a row of cells' pins, of `contact_set(row, net)`";
        let set = |argument: &str, value: Value| -> starlark::Result<Pins> {
            match PinSetValue::from_value(value) {
                Some(given) => Ok(Pins {
                    row: given.row.clone(),
                    half: given.half,
                    net: given.net.clone(),
                    filter: given.filter.clone(),
                }),
                None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
            }
        };
        let (a, b) = (set("a", a)?, set("b", b)?);
        let (below, _, _) = cells_row(&call, "b", &b.row, "a meet joins rows of cells' pins")?;
        if b.half == Half::Whole && below.right.is_some() {
            return Err(call.fail(format!(
                "`meet`'s `b` is a whole row with an axis, `{0}`: the rows' placement moves a \
                 half of a mirrored row with its image, so name a half, `left({0})` or \
                 `right({0})`",
                b.row
            )));
        }
        if a.net != b.net {
            return Err(call.fail(format!(
                "this `meet` joins pins of {:?} to pins of {:?}: two sets that touch are of one \
                 net",
                a.net, b.net
            )));
        }
        let text_of = |set: &Pins| pin_set_text(&set.row, set.half, &set.net, set.filter.as_ref());
        let layout = Layout::of(call.host);
        {
            let earlier = {
                let recorder = layout.recorder.borrow();
                recorder
                    .meets
                    .iter()
                    .map(|m| (m.a.clone(), m.b.clone(), call.line(&m.place)))
                    .collect::<Vec<_>>()
            };
            for set in [&a, &b] {
                for (ea, eb, line) in &earlier {
                    let overlap = match sets_overlap(&call, ea, set) {
                        SetOverlap::None => sets_overlap(&call, eb, set),
                        found => found,
                    };
                    match overlap {
                        SetOverlap::None => {}
                        SetOverlap::Same | SetOverlap::Subcell => {
                            return Err(call.fail(format!(
                                "{} meets others already, at line {line}: a set meets one other",
                                text_of(set),
                            )));
                        }
                        SetOverlap::Pin(pin) => {
                            return Err(call.fail(format!(
                                "{} meets others already (pin {pin:?}), at line {line}: a set \
                                 meets one other",
                                text_of(set),
                            )));
                        }
                    }
                }
            }
        }
        let text = format!("meet({}, {})", text_of(&a), text_of(&b));
        layout.recorder.borrow_mut().meets.push(MeetStated {
            a,
            b,
            text,
            place: call.place,
        });
        Ok(Value::new_none())
    }

    /// Two sets of pins, of rows of cells of one frame, on one net (Stick's
    /// `line_up`): `a` of the row that stands, `b` of the row, or of the
    /// half of a mirrored row, that the rows' placement moves across, with
    /// its image, so that the middle of `b`'s pins stands at the middle of
    /// `a`'s, the move rounded towards zero to the grid; in either order,
    /// with rows between, and joining nothing, as the script's own routing
    /// joins the pins; stated before `place_rows`, which places the
    /// line-ups stated before it with the meets.
    fn line_up<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "line_up")?;
        before_placement(
            &call,
            "line_up",
            "states how two rows of cells stand, which the rows are placed by",
            "state",
        )?;
        no_keywords(&call, "line_up", kwargs)?;
        let wanted = "a set of a row of cells' pins, of `contact_set(row, net)`";
        let set = |argument: &str, value: Value| -> starlark::Result<Pins> {
            match PinSetValue::from_value(value) {
                Some(given) => Ok(Pins {
                    row: given.row.clone(),
                    half: given.half,
                    net: given.net.clone(),
                    filter: given.filter.clone(),
                }),
                None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
            }
        };
        let (a, b) = (set("a", a)?, set("b", b)?);
        let (moved, _, _) = cells_row(
            &call,
            "b",
            &b.row,
            "a line-up places a row of cells by its cells' pins",
        )?;
        if b.half == Half::Whole && moved.right.is_some() {
            return Err(call.fail(format!(
                "`line_up`'s `b` is a whole row with an axis, `{0}`: the rows' placement moves a \
                 half of a mirrored row with its image, so name a half, `left({0})` or \
                 `right({0})`",
                b.row
            )));
        }
        if a.net != b.net {
            return Err(call.fail(format!(
                "this `line_up` lines up pins of {:?} with pins of {:?}: a line-up lines up the \
                 pins of one net, which a wire of the net joins, so name one net in both sets",
                a.net, b.net
            )));
        }
        if a.row == b.row {
            return Err(call.fail(format!(
                "this `line_up` lines up `{}` with itself: a line-up moves its `b`'s row to its \
                 `a`'s, so name two rows",
                a.row
            )));
        }
        let layout = Layout::of(call.host);
        layout.recorder.borrow_mut().line_ups.push(LineUpStated {
            a,
            b,
            place: call.place,
        });
        Ok(Value::new_none())
    }

    /// The rows of cells and passive rows `rows`, whose
    /// fill exclusions merge over the gaps between them, for the reason
    /// `why` (Stick's `exclude_fill`, `Layout.exclude_fill` of their
    /// instances and passive rows, each once); stated before `place_rows`,
    /// which keeps no fill marker's space between two of their cells or
    /// passive rows, and checks that no statement naming a passive row spans
    /// another statement's passive row in one frame's stack (rows.rs).
    fn exclude_fill<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "exclude_fill")?;
        before_placement(
            &call,
            "exclude_fill",
            "groups rows whose fill exclusions merge, which the rows are placed by",
            "state",
        )?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "exclude_fill", &keywords, &["why"])?;
        let Some(why) = keywords.get("why") else {
            return Err(call.fail("`exclude_fill` takes `why = `, which is left out"));
        };
        let why = str_of(
            &call,
            "why",
            why,
            "the reason, a str, which the sign-off table names",
        )?
        .to_string();
        // Refused here, at the script's place: the
        // drawing's `Layout.exclude_fill` refuses it too, at none.
        if why.trim().is_empty() {
            return Err(call.fail(
                "a blank `why`: say why the rows' cells keep the fill out, which the sign-off \
                 table names",
            ));
        }
        if args.items.is_empty() {
            return Err(call.fail(
                "`exclude_fill` names no row: name its rows of cells or passive rows, one or \
                 more",
            ));
        }
        let mut rows: Vec<String> = Vec::new();
        let mut members: Vec<String> = Vec::new();
        let mut passive_rows: Vec<String> = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("row {}", i + 1);
            let name = row_named(&call, &argument, *value, "a row of cells or a passive row")?;
            let found = fill_row(&call, &argument, &name)?;
            let recorder = Layout::of(call.host).recorder.borrow();
            let earlier = recorder
                .fills
                .iter()
                .find(|fill| fill.rows.contains(&name))
                .map(|fill| call.line(&fill.place));
            if rows.contains(&name) || earlier.is_some() {
                let first =
                    earlier.map_or_else(String::new, |line| format!(", first at line {line}"));
                return Err(call.fail(format!(
                    "`{name}` is excluded from the fill twice{first}: name each row once, in one \
                     `exclude_fill`"
                )));
            }
            rows.push(name);
            match found {
                FillRow::Cells(instances) => {
                    for member in instances {
                        if !members.contains(&member) {
                            members.push(member);
                        }
                    }
                }
                FillRow::Passive(row_name) => {
                    if !passive_rows.contains(&row_name) {
                        passive_rows.push(row_name);
                    }
                }
            }
        }
        Layout::of(call.host)
            .recorder
            .borrow_mut()
            .fills
            .push(FillStated {
                rows,
                members,
                passive_rows,
                why,
                place: call.place,
            });
        Ok(Value::new_none())
    }
}

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;
