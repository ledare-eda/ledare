// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' words and their placement, as `#[starlark_module]` functions
//! (proposals/done/procedural_layouts.md, "The rows and their placement"):
//! Stick's words for a row, `row`, `rail`, `resistors`, `capacitors` and `diodes`,
//! and the rows' `capacitor_units`, which no diagram writes yet, each
//! named first, and its gap statements, `least_gap` and `exact_gap`,
//! each giving a value that states nothing until `place_rows` takes it; and
//! `place_rows`, once, which places the rows and gives them. A row of cells
//! and the statements of rows of cells, `meet`, `line_up` and
//! `exclude_fill`, are cells.rs'.
//!
//! Each row's declaration is made by the rows' crate's own parsers and
//! checked by its own checks (rows/declarations.rs), as Stick's expansion
//! makes a diagram's (stick_expansion's `declarations`), with its source,
//! the script's file and the line of its word's call (`x.stk.star:12`),
//! and what the crate refuses of it stands at its word, after the code of
//! the call that it stands for, as a diagram's does. What needs the rows
//! as a list, a ring, which a bottom rail's `ring` names by its top rail,
//! the gaps between neighbours, a meet's rows, a line-up's and an
//! `exclude_fill`'s, stands at the word that states it, found at
//! `place_rows`; what the placement refuses of the rows, the rows'
//! problems, each after its row's source, a meet's and a line-up's after
//! its own, and the pairs' check against the schematic's, at `place_rows`.
//!
//! A keyword given None, written or computed, is as if left out, its
//! default holding, as stick_format.md's signatures say of a keyword that
//! may be left out (`F<T>? = default`), so that a script and a diagram
//! read one value alike; a keyword that must be given is left out where it
//! is None.

use std::collections::BTreeSet;

use buffa::MessageField;
use circuit_rust_proto::ledare::{Module, module};
use expansion_rust_proto::ledare::stick::{FrameIndex, Meeting};
use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};
use placement_rust_proto::ledare::rows::failure::Kind as FailureKind;
use placement_rust_proto::ledare::rows::{self as message, Declarations, place_result};
use procedural_host::{
    Call, Keywords, bool_of, described, known_keywords, listed, no_keywords, str_of,
};
use reference_kinds::Kind as Reference;
use rows::declarations::{
    self as declared, CapacitorUnits, Capacitors, CellRow, Diodes, FilterScope, Half, Item, LineUp,
    Meet, Pins, Resistors, SiteCandidate, Taps, Transistors, resolve_pin_site_filter,
};
use rows::messages::{
    gap_message, image_message, line_up_message, meet_message, row_message, value_message,
};
use rows::native::{Native, StatedGap};
use rows::text::Value as Given;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::structs::AllocStruct;
use starlark::values::{Heap, Value};
use statements::RowKind;

use crate::frames::{self, FrameAlign, ROWS};
use crate::host::{Layout, Mode};
use crate::interface::PlacedRowsValue;
use crate::recorder::{Declared, GapStated, Placed};
use crate::references::name_of;
use crate::values::{FrameValue, GapValue, RowValue};
use crate::words::{int_of, layout_call};

/// A row's `turned`, `value`, the argument of `word`, as Stick's: a dict of
/// each member, which `member` names, and its counterclockwise turn, an int,
/// or a list of members, each turned 180, in the order given. A member that
/// is none of the row's kinds, or a turn that is no int, is refused by name;
/// a member given twice, by the rows' crate.
pub(crate) fn turns(
    call: &Call,
    word: &str,
    value: Value,
    member: &dyn Fn(&Call, &str, Value) -> starlark::Result<String>,
) -> starlark::Result<Vec<(String, i64)>> {
    if let Some(list) = ListRef::from_value(value) {
        let what = format!("a member of `{word}`'s `turned`");
        return (list.content().iter())
            .map(|item| Ok((member(call, &what, *item)?, 180)))
            .collect();
    }
    let Some(dict) = DictRef::from_value(value) else {
        return Err(call.fail(format!(
            "`turned` is {}: a list of the members turned a half, or a dict of each and its \
             counterclockwise turn, 90, 180 or 270",
            described(value)
        )));
    };
    let what = format!("a key of `{word}`'s `turned`");
    dict.iter()
        .map(|(key, angle)| {
            let name = member(call, &what, key)?;
            let argument = format!("turned[{}]", key.to_repr());
            let wanted = format!("{name}'s counterclockwise turn, an int, 90, 180 or 270");
            Ok((name, int_of(call, &argument, angle, &wanted)?))
        })
        .collect()
}

/// The device that `value`, `what` of a passive row's word, names.
fn device(call: &Call, what: &str, value: Value) -> starlark::Result<String> {
    name_of(call, what, value, Reference::Part)
}

/// Refuses a call of `word`, which `does` something that the rows draw by,
/// after `place_rows`: "`row` declares a row, but the rows were placed at
/// line 11: declare it before `place_rows`".
pub(crate) fn before_placement(
    call: &Call,
    word: &str,
    does: &str,
    verb: &str,
) -> starlark::Result<()> {
    let recorder = Layout::of(call.host).recorder.borrow();
    match &recorder.placed {
        None => Ok(()),
        Some(placed) => Err(call.fail(format!(
            "`{word}` {does}, but the rows were placed at line {}: {verb} it before `place_rows`",
            call.line(&placed.place)
        ))),
    }
}

/// Refuses a row's word after `place_rows`.
pub(crate) fn row_before_placement(call: &Call, word: &str) -> starlark::Result<()> {
    before_placement(call, word, "declares a row", "declare")
}

/// A row's name, the argument `name`, a name as Python reads one, as a
/// stick diagram's label is (`file_format::is_name`), so that the rows'
/// names of its pins, `<row>.<...>`, read back, unless a row of that name
/// is declared already.
pub(crate) fn new_row_name(call: &Call, value: Value) -> starlark::Result<String> {
    let name = str_of(call, "name", value, "a row's name, a str")?;
    if !file_format::is_name(name) {
        return Err(call.fail(format!(
            "`name` is {}: a row's name is a name as Python reads one, as a stick diagram's \
             label is: an identifier, in Unicode's normal form NFKC, and no keyword",
            value.to_repr()
        )));
    }
    let first = Layout::of(call.host)
        .recorder
        .borrow()
        .row(name)
        .map(|row| call.line(&row.place));
    if let Some(line) = first {
        return Err(call.fail(format!(
            "the row `{name}` is declared twice, first at line {line}"
        )));
    }
    Ok(name.to_string())
}

/// The name of the row whose value `value` is, the argument `argument` of
/// `call`, where `wanted` says which rows it takes; refused where it is no
/// row's value.
pub(crate) fn row_named(
    call: &Call,
    argument: &str,
    value: Value,
    wanted: &str,
) -> starlark::Result<String> {
    let recorder = Layout::of(call.host).recorder.borrow();
    row_among(call, argument, value, wanted, &recorder.rows)
}

/// [`row_named`], whose refusal of a str says the rows of `declared`.
pub(crate) fn row_among(
    call: &Call,
    argument: &str,
    value: Value,
    wanted: &str,
    declared: &[Declared],
) -> starlark::Result<String> {
    if let Some(row) = RowValue::from_value(value) {
        return Ok(row.name.clone());
    }
    let Some(text) = value.unpack_str() else {
        return Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value))));
    };
    let rows: Vec<&str> = declared.iter().map(|row| row.name.as_str()).collect();
    Err(call.fail(if rows.contains(&text) {
        format!(
            "`{argument}` is the str {text:?}, a row's name: pass the row itself, the value that \
             the call which names it gave"
        )
    } else if rows.is_empty() {
        format!("`{argument}` is the str {text:?}: {wanted}")
    } else {
        format!(
            "`{argument}` is the str {text:?}: {wanted}; the rows that the script declares are {}",
            listed(&rows)
        )
    }))
}

/// Where the call stands as a row's source: the script's file and the line
/// of the call, `x.stk.star:12`.
pub(crate) fn source(call: &Call) -> String {
    format!(
        "{}:{}",
        Layout::of(call.host).inputs.file(),
        call.line(&call.place)
    )
}

/// The call's failure of what the rows' crate refuses of a declaration,
/// after the code of the call that it stands for, as Stick's expansion
/// words it.
pub(crate) fn refused(call: &Call, code: &str, wrong: declared::Wrong) -> starlark::Error {
    call.fail(format!("{code}: {wrong}"))
}

/// Records the row `row` that `word` declares, named `name`, of the guard
/// ring whose top rail `ring` names where it is a ring's bottom rail, and
/// gives its value.
pub(crate) fn declare<'v>(
    call: Call,
    word: &'static str,
    name: String,
    row: Native,
    ring: Option<String>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let index = {
        let mut recorder = Layout::of(call.host).recorder.borrow_mut();
        recorder.rows.push(Declared {
            name: name.clone(),
            row,
            ring,
            place: call.place,
            taken: false,
            subcells: Vec::new(),
        });
        recorder.rows.len() - 1
    };
    Ok(eval.heap().alloc(RowValue { word, name, index }))
}

/// Records the gap that `word` states between the rows named `a` and `b`,
/// `nm` long as `gap` makes it, or none where `nm` is None, and gives its
/// value.
fn gap_word<'v>(
    word: &'static str,
    gap: fn(i64) -> StatedGap,
    a: Value<'v>,
    b: Value<'v>,
    nm: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = layout_call(eval, word)?;
    before_placement(&call, word, "states a gap between rows", "state")?;
    no_keywords(&call, word, kwargs)?;
    let frame = |value: Value<'v>| FrameValue::from_value(value).map(|f| f.name.clone());
    let (of, a, b) = match (frame(a), frame(b)) {
        (Some(a), Some(b)) => ("frame", a, b),
        (None, None) => {
            let wanted = "a row, or a frame, as its word gave it";
            let a = row_named(&call, "a", a, wanted)?;
            ("row", a, row_named(&call, "b", b, wanted)?)
        }
        (first, _) => {
            let other = if first.is_some() { b } else { a };
            return Err(call.fail(format!(
                "`{word}` takes a frame and {}: a gap is between two rows or between two frames",
                described(other)
            )));
        }
    };
    let stated = if nm.is_none() {
        None
    } else {
        let nm = int_of(&call, "nm", nm, "a gap, an int of nm, or None for none")?;
        if nm < 0 {
            return Err(call.fail(format!(
                "`nm` is {nm}: a gap is a whole number of nm from 0, or None for none"
            )));
        }
        Some(gap(nm))
    };
    let index = {
        let mut recorder = Layout::of(call.host).recorder.borrow_mut();
        recorder.gaps.push(GapStated {
            word,
            of,
            a: a.clone(),
            b: b.clone(),
            gap: stated,
            place: call.place,
            taken: false,
        });
        recorder.gaps.len() - 1
    };
    Ok(eval.heap().alloc(GapValue { word, a, b, index }))
}

/// What the placement's refusal of `declarations` says, `problems`: the
/// rows' own problems as `DeclarationError` renders them, each after its
/// row's source, or its failure in its words, a length past what its ints
/// hold among them, of a gap or a size that the script states; a failure of
/// another kind, which Python's placement raised as no `ValueError` or
/// `OverflowError`, said as a fault of Ledare's.
fn placement_refusal(problems: &message::Problems, declarations: &Declarations) -> String {
    if rows::messages::has_problems(problems) {
        return rows::messages::rendered(problems, declarations);
    }
    let failure = problems.failure.as_option().cloned().unwrap_or_default();
    match failure.kind.as_known() {
        Some(
            FailureKind::ROWS
            | FailureKind::DECLARATION
            | FailureKind::VALUE
            | FailureKind::OVERFLOW,
        ) => failure.words,
        kind => format!(
            "the rows' placement failed ({}), a fault of Ledare's: {}",
            kind.map_or_else(|| format!("{:?}", failure.kind), |kind| format!("{kind:?}")),
            failure.words
        ),
    }
}

/// What the pairs' check (`rows_inputs::check_pairs_among`) refuses of
/// `declarations` of `inputs`' circuit, among the subcells that their rows
/// of cells place, as Stick's rows step checks a diagram's, in its words;
/// a part that the package lacks said as a fault of Ledare's. The rows'
/// refusal in a subcell's run names the subcell, as Stick's does
/// (`rows::placing::unplaced`): one function may draw several, as a tile
/// `tile(g)` does, and its rows' source lines don't tell them apart.
fn pairs_refusal(layout: &Layout, declarations: &Declarations) -> Option<String> {
    use circuit::symmetry::Failure as Symmetry;
    use rows_inputs::Failure;
    let inputs = layout.inputs;
    let checked = rows_inputs::check_pairs_for(
        inputs.package(),
        inputs.module(),
        declarations,
        inputs.subcells(),
        layout.subcell,
    );
    match checked {
        Ok(()) => None,
        Err(Failure::Rows(words)) => Some(match inputs.part() {
            Some(part) => format!("the rows of the subcell `{}`: {words}", part.name),
            None => words,
        }),
        Err(Failure::Circuit(Symmetry::Symmetry(words))) => Some(words),
        Err(Failure::Circuit(Symmetry::Unsupported(unsupported))) => Some(unsupported.0),
        Err(Failure::Circuit(Symmetry::Missing(missing))) => Some(format!(
            "the rows' pairs can't be checked, a fault of Ledare's: the circuit lacks {}",
            missing.0
        )),
    }
}

/// `rect`'s value: a struct of `x0`, `y0`, `x1` and `y1`, and `cx` and
/// `cy`, its centre rounded down, as Python's `Rect.cx`, in nm.
pub(crate) fn rect_value<'v>(rect: &cell_rust_proto::ledare::Rect, heap: Heap<'v>) -> Value<'v> {
    let centre = |a: i64, b: i64| (i128::from(a) + i128::from(b)).div_euclid(2) as i64;
    heap.alloc(AllocStruct([
        ("x0", heap.alloc(rect.x0)),
        ("y0", heap.alloc(rect.y0)),
        ("x1", heap.alloc(rect.x1)),
        ("y1", heap.alloc(rect.y1)),
        ("cx", heap.alloc(centre(rect.x0, rect.x1))),
        ("cy", heap.alloc(centre(rect.y0, rect.y1))),
    ]))
}

/// The placed rows' value, as `place_rows` gives it: its dict `.pins` and
/// `.cell(...)`, which looks a placed cell up, an instance or a private
/// subcell.
fn rows_value<'v>(
    rows: &Rows,
    module: &Module,
    subcell_rows: Vec<(String, String, Vec<String>)>,
    heap: Heap<'v>,
) -> Value<'v> {
    let direct_instances: BTreeSet<String> = match &module.body {
        Some(module::Body::Netlist(netlist)) => {
            netlist.instances.iter().map(|i| i.name.clone()).collect()
        }
        _ => BTreeSet::new(),
    };
    heap.alloc(PlacedRowsValue {
        rows: rows.clone(),
        direct_instances,
        subcell_rows,
    })
}

/// Scope adapter implementing [`FilterScope`] over one placed row (or half)
/// and the block's schematic module.
pub(crate) struct ScriptRowScope<'a> {
    pub row_name: &'a str,
    pub half: Half,
    pub declared: &'a Native,
    pub module: &'a Module,
    pub contacts: &'a [Contact],
}

impl FilterScope for ScriptRowScope<'_> {
    fn scope_name(&self) -> String {
        crate::values::half_text(self.row_name, self.half)
    }

    fn is_device_row(&self) -> bool {
        !matches!(self.declared, Native::Instances(_))
    }

    fn has_device(&self, device: &str) -> bool {
        match self.declared {
            Native::Instances(cells) => match self.half {
                Half::Whole => cells.names().iter().any(|n| n == device),
                Half::Left => cells.left.iter().any(|n| n == device),
                Half::Right => cells
                    .right
                    .as_ref()
                    .is_some_and(|r| r.iter().any(|n| n == device)),
            },
            _ => self.contacts.iter().any(|c| c.device == device),
        }
    }

    fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
        let mut nets: Vec<&str> = Vec::new();
        if let Some(module::Body::Netlist(netlist)) = &self.module.body
            && let Some(inst) = netlist.instances.iter().find(|i| i.name == device)
        {
            for conn in &inst.connections {
                if conn.port == terminal && !nets.contains(&conn.net.as_str()) {
                    nets.push(conn.net.as_str());
                }
            }
        }
        if nets.is_empty() {
            for c in self.contacts {
                if c.device == device
                    && c.terminal == terminal
                    && let Some(net) = c.shape.as_option().map(|s| s.net.as_str())
                    && !nets.contains(&net)
                {
                    nets.push(net);
                }
            }
        }
        nets
    }
}

/// Resolves the placed contacts of `set` in left-to-right order, returning the
/// row and selected contacts (omitting `optional_site` contacts by default and
/// applying any pin/site filter).
pub(crate) fn resolve_pin_set_contacts<'a>(
    rows: &'a Rows,
    declared_rows: &[Declared],
    module: &Module,
    set: &Pins,
) -> Result<Option<(&'a Row, Vec<&'a Contact>)>, String> {
    let fallback = Native::Other(rows::text::Value::None);
    let declared = declared_rows
        .iter()
        .find(|d| d.name == set.row)
        .map_or(&fallback, |d| &d.row);
    resolve_set_contacts_with_declared(rows, declared, module, set)
}

fn resolve_set_contacts_with_declared<'a>(
    rows: &'a Rows,
    declared: &Native,
    module: &Module,
    set: &Pins,
) -> Result<Option<(&'a Row, Vec<&'a Contact>)>, String> {
    let Some(row) = rows.rows.iter().find(|r| r.name == set.row) else {
        return Ok(None);
    };
    let axis = rows
        .frames
        .iter()
        .find(|f| f.name == row.frame)
        .map_or(0, |f| f.offset);
    let window = |c: &Contact| {
        c.shape
            .as_option()
            .and_then(|s| s.rect.as_option())
            .cloned()
            .unwrap_or_default()
    };
    let mut found: Vec<&Contact> = row
        .contacts
        .iter()
        .filter(|c| {
            matches!(
                c.kind.as_known(),
                Some(ContactKind::TERMINAL | ContactKind::RAIL)
            ) && c.shape.as_option().is_some_and(|s| s.net == set.net)
        })
        .filter(|c| {
            let w = window(c);
            match set.half {
                Half::Whole => true,
                Half::Left => w.x0 <= axis,
                Half::Right => w.x1 >= axis,
            }
        })
        .collect();
    found.sort_by_key(|c| {
        let w = window(c);
        i128::from(w.x0) + i128::from(w.x1)
    });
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
        row_name: &set.row,
        half: set.half,
        declared,
        module,
        contacts: &row.contacts,
    };
    let selected =
        resolve_pin_site_filter(&candidates, &set.net, set.filter.as_ref(), &scope, true)?;
    Ok(Some((
        row,
        selected.into_iter().map(|idx| found[idx]).collect(),
    )))
}

/// The names of the pins of `set` as `rows` place them, left to right: of
/// its row's cells, or of its half's, those on its net, the cells'
/// terminals and rails, omitting `optional_site` contacts by default and
/// resolving any pin/site filter.
fn set_pins(
    rows: &Rows,
    all_rows: &[(String, String, Native)],
    module: &Module,
    set: &Pins,
) -> Result<Vec<String>, String> {
    let fallback = Native::Other(rows::text::Value::None);
    let declared = all_rows
        .iter()
        .find(|(n, _, _)| n == &set.row)
        .map_or(&fallback, |(_, _, d)| d);
    let Some((_, contacts)) = resolve_set_contacts_with_declared(rows, declared, module, set)?
    else {
        return Ok(Vec::new());
    };
    Ok(contacts.into_iter().map(|c| c.name.clone()).collect())
}

/// The message of a stated gap and its source (`StatedGap.source`).
fn sourced_gap((gap, source): &(StatedGap, String)) -> message::StatedGap {
    message::StatedGap {
        source: source.clone(),
        ..gap_message(gap)
    }
}

/// The rows' words and `place_rows`.
#[starlark_module]
pub(crate) fn rows_words(builder: &mut GlobalsBuilder) {
    /// A row of transistors named `name`, of the devices of `pattern`, left
    /// to right, `|` its axis where it is mirrored; its sources and drains
    /// facing `sd`, "up" or "down", with `dummies` dummy fingers at each
    /// end and its ends `butted` to taps.
    fn row<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "row")?;
        row_before_placement(&call, "row")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "row", &keywords, &["sd", "dummies", "butted"])?;
        let name = new_row_name(&call, name)?;
        let text = str_of(
            &call,
            "pattern",
            pattern,
            "a row's devices, a str, as \"M1 M2 | M2 M1\"",
        )?;
        let Some(sd) = keywords.given("sd") else {
            return Err(call.fail("`row` takes `sd = `, which is left out"));
        };
        let sd = str_of(
            &call,
            "sd",
            sd,
            "\"up\" or \"down\", where the row's sources and drains face",
        )?;
        let dummies = match keywords.given("dummies") {
            None => 0,
            Some(value) => int_of(
                &call,
                "dummies",
                value,
                "the dummy fingers at each of the row's ends, an int",
            )?,
        };
        let butted = match keywords.given("butted") {
            None => false,
            Some(value) => bool_of(&call, "butted", value)?,
        };
        let (sd, dummies, butted) = (Given::from(sd), Given::Int(dummies), Given::Bool(butted));
        let pattern = declared::row(text, &sd, &dummies, &butted).map_err(|wrong| {
            refused(
                &call,
                &declared::row_call(text, &sd, &dummies, &butted),
                wrong,
            )
        })?;
        let row = Native::Cell(CellRow::Transistors(Transistors {
            name: name.clone(),
            left: pattern.left,
            right: pattern.right,
            marks: pattern.marks,
            sd,
            dummies,
            butted,
            source: Some(source(&call)),
        }));
        declare(call, "row", name, row, None, eval)
    }

    /// A row of taps named `name`, on `net`, `contact_rows` rows of
    /// contacts high or its rail `width` nm high; the bottom rail of a
    /// guard ring whose top rail `ring` names.
    fn rail<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "rail")?;
        row_before_placement(&call, "rail")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "rail", &keywords, &["contact_rows", "width", "ring"])?;
        let name = new_row_name(&call, name)?;
        let net = name_of(&call, "`rail`'s `net`", net, Reference::Net)?;
        let contact_rows = match keywords.given("contact_rows") {
            None => 1,
            Some(value) => int_of(
                &call,
                "contact_rows",
                value,
                "the tap's rows of contacts, an int",
            )?,
        };
        let width = match keywords.given("width") {
            None => Given::None,
            Some(value) => Given::Int(int_of(
                &call,
                "width",
                value,
                "the rail's height, an int of nm, or None for the PDK's least",
            )?),
        };
        let ring = match keywords.given("ring") {
            None => None,
            Some(value) => Some(row_named(
                &call,
                "ring",
                value,
                "the guard ring's top rail, as `rail(...)` gave it, or None",
            )?),
        };
        let taps = Taps {
            name: name.clone(),
            rail_width: width,
            contact_rows: Given::Int(contact_rows),
            source: Some(source(&call)),
            ..Taps::on(&net)
        };
        declared::check_taps(&taps)
            .map_err(|wrong| refused(&call, &declared::taps_repr(&taps), wrong))?;
        declare(
            call,
            "rail",
            name,
            Native::Cell(CellRow::Taps(taps)),
            ring,
            eval,
        )
    }

    /// A row of resistors named `name`, of the units of `pattern`, left to
    /// right, `|` its axis where it is mirrored, its substrate tap on `tap`
    /// ("down" below the resistors, or "up" above them), those of `turned`
    /// turned counterclockwise, as Stick's `turned` says: a half, 180,
    /// stands a unit upside down, and a quarter, 90 or 270, lays it across.
    fn resistors<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "resistors")?;
        row_before_placement(&call, "resistors")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "resistors", &keywords, &["tap", "turned"])?;
        let name = new_row_name(&call, name)?;
        let text = str_of(
            &call,
            "pattern",
            pattern,
            "a row's resistors, a str, as \"R1 R2 | R2 R1\"",
        )?;
        let tap_value = keywords.given("tap").ok_or_else(|| {
            call.fail(
                "`resistors` takes `tap = `, which is left out: write `tap = \"down\"` (tap \
                 below) or `tap = \"up\"` (tap above)",
            )
        })?;
        let tap_text = str_of(
            &call,
            "tap",
            tap_value,
            "the side of the resistors where their substrate tap stands, \"down\" or \"up\"",
        )?;
        let turned = match keywords.given("turned") {
            None => Vec::new(),
            Some(value) => turns(&call, "resistors", value, &device)?,
        };
        // Its units' half turns are its `flipped`, and its quarter turns
        // its `turned`, as a diagram's `resistors` reads them.
        let turns = declared::resistors_turns(&turned)
            .map_err(|wrong| call.fail(format!("`resistors`' `turned` {wrong}")))?;
        let named = Given::Str(name.clone());
        let tap = Given::Str(tap_text.to_string());
        let (left, right) = declared::resistors(text, None, &tap).map_err(|wrong| {
            refused(&call, &declared::resistors_call(text, &named, &tap), wrong)
        })?;
        let found = Resistors {
            left,
            right,
            name: named,
            tap,
            flipped: Given::Tuple(
                turns
                    .flipped
                    .iter()
                    .map(|n| Given::from(n.as_str()))
                    .collect(),
            ),
            flipped_names: turns.flipped,
            turned: turns.turned,
            source: Some(source(&call)),
        };
        declared::check_resistors(&found)
            .map_err(|wrong| refused(&call, &declared::resistors_repr(&found), wrong))?;
        declare(
            call,
            "resistors",
            name,
            Native::Resistors(found),
            None,
            eval,
        )
    }

    /// A row of one capacitor named `name`, the capacitor of `pattern`, its
    /// bottom plate's cuts `contacts` of its top plates, "left" or "right",
    /// as drawn, and `turned` its turn, counterclockwise, 90, 180 or 270,
    /// the side of its cuts turning with it, as Stick's `turned` says.
    fn capacitors<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "capacitors")?;
        row_before_placement(&call, "capacitors")?;
        let keywords = Keywords::new(kwargs);
        if let Some(unknown) = keywords.unknown(&["contacts", "turned"]) {
            return Err(call.fail(format!(
                "`capacitors` takes no `{unknown}`: its keywords are `contacts` and `turned`"
            )));
        }
        let turned = match keywords.given("turned") {
            None => Vec::new(),
            Some(value) => turns(&call, "capacitors", value, &device)?,
        };
        let name = new_row_name(&call, name)?;
        let text = str_of(
            &call,
            "pattern",
            pattern,
            "a row's capacitor, a str, as \"C1\"",
        )?;
        let Some(contacts) = keywords.given("contacts") else {
            return Err(call.fail("`capacitors` takes `contacts = `, which is left out"));
        };
        let contacts = Given::from(str_of(
            &call,
            "contacts",
            contacts,
            "\"left\" or \"right\", the side of the top plates that the bottom plate's cuts \
             stand on",
        )?);
        let named = Given::Str(name.clone());
        let names = declared::capacitors(text, &contacts).map_err(|wrong| {
            refused(
                &call,
                &declared::capacitors_call(text, &named, &contacts),
                wrong,
            )
        })?;
        let found = Capacitors {
            names,
            name: named,
            contacts,
            turned,
            source: Some(source(&call)),
        };
        declared::check_capacitors(&found)
            .map_err(|wrong| refused(&call, &declared::capacitors_repr(&found), wrong))?;
        declare(
            call,
            "capacitors",
            name,
            Native::Capacitors(found),
            None,
            eval,
        )
    }

    /// A row of one diode named `name`, the diode of `pattern`, drawn with
    /// its own tap, whose rail, its terminal in the substrate or the well,
    /// is the row's (`<name>.rail`), as a row of resistors' is.
    fn diodes<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "diodes")?;
        row_before_placement(&call, "diodes")?;
        no_keywords(&call, "diodes", kwargs)?;
        let name = new_row_name(&call, name)?;
        let text = str_of(&call, "pattern", pattern, "a row's diode, a str, as \"D1\"")?;
        let named = Given::Str(name.clone());
        let names = declared::diodes(text)
            .map_err(|wrong| refused(&call, &declared::diodes_call(text, &named), wrong))?;
        let found = Diodes {
            names,
            name: named,
            source: Some(source(&call)),
        };
        declared::check_diodes(&found)
            .map_err(|wrong| refused(&call, &declared::diodes_repr(&found), wrong))?;
        declare(call, "diodes", name, Native::Diodes(found), None, eval)
    }

    /// A row of capacitor units named `name`, of `pattern`, left to right,
    /// a capacitor of the schematic at each place, of which it draws one
    /// unit, or `-`, an empty place, with `|` at most once for an axis
    /// between equal halves; each unit's leg leaving it `legs`,
    /// "down" or "up", towards its channel; and `turned` its capacitors'
    /// turns, counterclockwise, 90, 180 or 270, every unit of one about its
    /// own centre, its leg on the row's side, a mirrored pair turned a
    /// quarter both or neither, as Stick's `turned` says
    /// (docs/layout.md, "Rows of capacitor units").
    fn capacitor_units<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "capacitor_units")?;
        row_before_placement(&call, "capacitor_units")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "capacitor_units", &keywords, &["legs", "turned"])?;
        let turned = match keywords.given("turned") {
            None => Vec::new(),
            Some(value) => turns(&call, "capacitor_units", value, &device)?,
        };
        let name = new_row_name(&call, name)?;
        let text = str_of(
            &call,
            "pattern",
            pattern,
            "a row's units, a str, a capacitor or \"-\" at each place, with \"|\" for an axis, \
             as \"C1 C2 | C1 C2\"",
        )?;
        let Some(legs) = keywords.given("legs") else {
            return Err(call.fail("`capacitor_units` takes `legs = `, which is left out"));
        };
        let legs = Given::from(str_of(
            &call,
            "legs",
            legs,
            "\"down\" or \"up\", the side that the units' legs leave them from",
        )?);
        let named = Given::Str(name.clone());
        let (places, right) = declared::capacitor_units(text, &legs).map_err(|wrong| {
            refused(
                &call,
                &declared::capacitor_units_call(text, &named, &legs),
                wrong,
            )
        })?;
        let found = CapacitorUnits {
            places,
            right,
            name: named,
            legs,
            turned,
            source: Some(source(&call)),
        };
        declared::check_capacitor_units(&found)
            .map_err(|wrong| refused(&call, &declared::capacitor_units_repr(&found), wrong))?;
        declare(
            call,
            "capacitor_units",
            name,
            Native::CapacitorUnits(found),
            None,
            eval,
        )
    }

    /// A gap at least `nm` nm between the neighbouring rows, or frames,
    /// `a` and `b`; none where `nm` is None.
    fn least_gap<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(require = pos)] nm: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        gap_word("least_gap", StatedGap::AtLeast, a, b, nm, kwargs, eval)
    }

    /// A gap of `nm` nm between the neighbouring rows, or frames, `a`
    /// and `b`; none where `nm` is None.
    fn exact_gap<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(require = pos)] nm: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        gap_word("exact_gap", StatedGap::Nm, a, b, nm, kwargs, eval)
    }

    /// Places `rows`, from the top down, with the gaps between neighbours
    /// that `gaps` states, the others `auto`, and the meets, the line-ups
    /// and the fill's groups of rows of cells stated before it, its rows of
    /// cells as the children's cells and the subcells' that the run is
    /// given; or, where
    /// `rows` is a list of frames, two or more, each of `frame(...)`, places
    /// them side by side, left to right, each about an axis of its own, with
    /// the gaps between them that `gaps` states, aligned as `align` says,
    /// "top", "bottom" or a tuple of rows, one of each frame, whose
    /// rails stand level (Python's `Layout.place_frames`, a diagram's
    /// frames); called once. Gives the placed rows, whose `contacts`
    /// are every contact of the rows by its name, a cell's pin
    /// `<row>.<instance>.<port>`, or `<row>.<instance>.<port>.<k>` of a port
    /// of several. Where the run plans the script's cuts, it takes the rows
    /// of its list, or of its frames, and stops the function, placing
    /// nothing (plan.rs).
    fn place_rows<'v>(
        #[starlark(require = pos)] rows: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "place_rows")?;
        let layout = Layout::of(call.host);
        let first = layout
            .recorder
            .borrow()
            .placed
            .as_ref()
            .map(|placed| call.line(&placed.place));
        if let Some(line) = first {
            return Err(call.fail(format!(
                "`place_rows` is called once, and was at line {line}"
            )));
        }
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "place_rows", &keywords, &["gaps", "align", "images"])?;
        let Some(list) = ListRef::from_value(rows) else {
            return Err(call.fail(format!("`rows` is {}: {ROWS}", described(rows))));
        };
        let placing = frames::placing(
            &call,
            list.content(),
            keywords.given("gaps"),
            keywords.given("align"),
            keywords.given("images"),
        )?;
        {
            let mut recorder = layout.recorder.borrow_mut();
            for laid in &placing.frames {
                for &index in &laid.rows {
                    recorder.rows[index].taken = true;
                }
                for &index in &laid.gaps {
                    recorder.gaps[index].taken = true;
                }
            }
            for &index in &placing.between {
                recorder.gaps[index].taken = true;
            }
            for item in list.content() {
                if let Some(frame) = FrameValue::from_value(*item) {
                    recorder.frames[frame.index].taken = true;
                }
            }
            if placing.frames.len() == 1 {
                let frame = &placing.frames[0];
                recorder.images = frame
                    .images
                    .iter()
                    .map(|img| (frame.rows[img.a], frame.rows[img.b], img.across))
                    .collect();
            }
            // A plan reads the rows that the cut takes, its devices, its
            // instances and the subcells that it places, and runs no
            // further: its rows of cells' cells aren't drawn yet (plan.rs).
            if layout.mode == Mode::Plan {
                recorder.planned = Some(call.place.clone());
                layout.stopped.set(true);
                return Err(call.fail("the plan of the script's cuts stops at `place_rows`"));
            }
        }
        let recorder = layout.recorder.borrow();
        let several = placing.frames.len() > 1;
        let mut declared_frames: Vec<message::DeclaredFrame> = Vec::new();
        // Each row's name, its frame's and its declaration, frame by frame,
        // as the placement places them.
        let mut all_rows: Vec<(String, String, Native)> = Vec::new();
        // Each frame's rows' names and gaps, which its meets stand in.
        let mut framed: Vec<(&frames::Laid, Vec<&str>, Vec<StatedGap>)> = Vec::new();
        for laid in &placing.frames {
            let declared_rows: Vec<&Declared> =
                laid.rows.iter().map(|&i| &recorder.rows[i]).collect();
            let names: Vec<&str> = declared_rows.iter().map(|row| row.name.as_str()).collect();
            let mut natives: Vec<Native> =
                declared_rows.iter().map(|row| row.row.clone()).collect();
            // The guard rings, the inner of two first, as Stick's expansion
            // states them: a rail whose `ring` names another is the bottom of a
            // ring, from that rail, above it, to itself.
            for (k, bottom) in declared_rows.iter().enumerate() {
                let Some(top_name) = &bottom.ring else {
                    continue;
                };
                let top = names[..k]
                    .iter()
                    .position(|name| *name == top_name.as_str())
                    .filter(|&t| matches!(natives[t], Native::Cell(CellRow::Taps(_))));
                let Some(top) = top else {
                    return Err(call.host.fail(
                        &bottom.place,
                        format!(
                            "the ring's top, `{top_name}`, is no rail above `{}` in {}",
                            bottom.name, laid.list
                        ),
                    ));
                };
                let items: Vec<Item> = natives[top..=k]
                    .iter()
                    .map(|row| match row {
                        Native::Cell(cell) => Item::Row(cell.clone()),
                        other => Item::Other(other.name_value()),
                    })
                    .collect();
                let ring = Given::Str(top_name.clone());
                match declared::ring(&items, &ring) {
                    Ok(around) => {
                        for j in [top, k] {
                            if let Native::Cell(CellRow::Taps(taps)) = &mut natives[j] {
                                taps.ring = top_name.clone();
                                taps.around = around.clone();
                            }
                        }
                    }
                    Err(wrong) => {
                        let code = declared::ring_call(&items, &ring);
                        return Err(call.host.fail(&bottom.place, format!("{code}: {wrong}")));
                    }
                }
            }
            // The gaps between neighbours that the gaps' words state, every
            // other `auto`, at least 0 nm, where one states any.
            let sourced =
                frames::stated_gaps(&call, &recorder, &names, &laid.gaps, ("row", &laid.list))?;
            declared_frames.push(message::DeclaredFrame {
                name: laid.name.clone(),
                rows: natives.iter().map(row_message).collect(),
                gaps: sourced.iter().map(sourced_gap).collect(),
                images: laid.images.iter().map(image_message).collect(),
                ..Default::default()
            });
            let stated: Vec<StatedGap> = sourced.into_iter().map(|(gap, _)| gap).collect();
            for (name, native) in names.iter().zip(&natives) {
                all_rows.push((name.to_string(), laid.name.clone(), native.clone()));
            }
            framed.push((laid, names, stated));
        }
        // The gaps between the frames, as between a frame's rows.
        let frame_names: Vec<&str> = placing.frames.iter().map(|f| f.name.as_str()).collect();
        let between = frames::stated_gaps(
            &call,
            &recorder,
            &frame_names,
            &placing.between,
            ("frame", "`place_rows`' list"),
        )?;
        // The meets stated before it, each of two rows of one frame's list,
        // `a`'s right above `b`'s, their gap pinned at 0 by a gap that it
        // takes, as Stick's front end holds a diagram's, each with its
        // source, the script's file and the line of its call, which the
        // placement's refusal of it stands after.
        let inputs = layout.inputs;
        // What holds every row, as a refusal of a row that none holds says it.
        let lists = if several {
            "the frames' lists"
        } else {
            "`place_rows`' list"
        };
        let mut meets = Vec::new();
        for meet in &recorder.meets {
            let held = |row: &str| framed.iter().position(|(_, names, _)| names.contains(&row));
            let Some(f) = held(&meet.a.row).or_else(|| held(&meet.b.row)) else {
                return Err(call.host.fail(
                    &meet.place,
                    format!("`meet` names `{}`, which is no row of {lists}", meet.a.row),
                ));
            };
            let (laid, names, stated) = &framed[f];
            let at = |name: &str| names.iter().position(|n| *n == name);
            let (upper, lower) = match (at(&meet.a.row), at(&meet.b.row)) {
                (Some(x), Some(y)) => (x, y),
                (x, _) => {
                    let missing = if x.is_none() {
                        &meet.a.row
                    } else {
                        &meet.b.row
                    };
                    let words = if held(missing).is_some() {
                        format!(
                            "`meet` names `{missing}`, which stands in another frame than `{}`: \
                             `meet`'s rows are next to each other in one frame's list, as frames \
                             side by side stand as far apart as the rules between their shapes \
                             ask, their cells' among them",
                            if x.is_none() {
                                &meet.b.row
                            } else {
                                &meet.a.row
                            }
                        )
                    } else {
                        format!("`meet` names `{missing}`, which is no row of {lists}")
                    };
                    return Err(call.host.fail(&meet.place, words));
                }
            };
            let (a, b) = (&meet.a.row, &meet.b.row);
            if upper == lower + 1 {
                return Err(call.host.fail(
                    &meet.place,
                    format!(
                        "`{a}` stands below `{b}` in {}: `meet`'s `a` is the row above, so give \
                         `{b}`'s set first",
                        laid.list
                    ),
                ));
            }
            if lower != upper + 1 {
                return Err(call.host.fail(
                    &meet.place,
                    format!(
                        "`{a}` and `{b}` don't abut: `meet`'s rows are next to each other in {}; \
                         to stand pins that don't touch one under the other, call `line_up`, \
                         which takes any two rows of a list",
                        laid.list
                    ),
                ));
            }
            if !matches!(stated.get(upper), Some(StatedGap::Nm(0))) {
                return Err(call.host.fail(
                    &meet.place,
                    format!(
                        "this `meet`'s rows, `{a}` and `{b}`, abut: state `exact_gap({a}, \
                         {b}, 0)` in {}, as the rows' placement places a meet only where that \
                         gap is pinned at 0; or, where the pins aren't to touch, call `line_up`, \
                         which asks no gap",
                        laid.gaps_words
                    ),
                ));
            }
            meets.push(meet_message(&Meet {
                a: meet.a.clone(),
                b: meet.b.clone(),
                source: Some(format!("{}:{}", inputs.file(), call.line(&meet.place))),
            }));
        }
        // The line-ups stated before it, each of two rows of one frame's
        // list, in either order and with rows between, their gap as the
        // gaps' words state it, each with its source, as a meet's.
        let mut line_ups = Vec::new();
        for line_up in &recorder.line_ups {
            let held = |row: &str| framed.iter().position(|(_, names, _)| names.contains(&row));
            let (a, b) = (&line_up.a.row, &line_up.b.row);
            match (held(a), held(b)) {
                (Some(f), Some(g)) if f != g => {
                    return Err(call.host.fail(
                        &line_up.place,
                        format!(
                            "`line_up` names `{b}`, which stands in another frame than `{a}`: a \
                             line-up places a row by another row of its frame, as frames side by \
                             side stand at their gaps and alignment, so place both rows in one \
                             frame's list"
                        ),
                    ));
                }
                (Some(_), Some(_)) => {}
                (missing, _) => {
                    let missing = if missing.is_none() { a } else { b };
                    return Err(call.host.fail(
                        &line_up.place,
                        format!(
                            "`line_up` names `{missing}`, which is no row of {lists}: a line-up \
                             places a row by another row of its frame, so place `{missing}` in \
                             the list of the row that it lines up with"
                        ),
                    ));
                }
            }
            line_ups.push(line_up_message(&LineUp {
                a: line_up.a.clone(),
                b: line_up.b.clone(),
                source: Some(format!("{}:{}", inputs.file(), call.line(&line_up.place))),
            }));
        }
        // The rows whose fill exclusions merge, each of its list; where a
        // statement's named passive rows span another statement's passive row
        // in one frame's stack, refuse at the statement before anything is
        // drawn (mixed block+passive spans and blocks-only bridges are left
        // to `finish`'s geometric check). Each becomes a `FillGroup` of its
        // instances and passive rows, which the placement keeps no fill
        // marker's space within.
        let mut passive_owner: std::collections::BTreeMap<&str, usize> =
            std::collections::BTreeMap::new();
        for (idx, fill) in recorder.fills.iter().enumerate() {
            if let Some(missing) = fill
                .rows
                .iter()
                .find(|r| !all_rows.iter().any(|(name, _, _)| name == *r))
            {
                return Err(call.host.fail(
                    &fill.place,
                    format!("`exclude_fill` names `{missing}`, which is no row of {lists}"),
                ));
            }
            for row in &fill.passive_rows {
                passive_owner.entry(row.as_str()).or_insert(idx);
            }
        }
        let mut fill_groups = Vec::new();
        for (idx, fill) in recorder.fills.iter().enumerate() {
            if fill.passive_rows.len() >= 2 {
                for (_, names, _) in &framed {
                    let positions: Vec<usize> = names
                        .iter()
                        .enumerate()
                        .filter(|(_, name)| fill.passive_rows.iter().any(|r| r == *name))
                        .map(|(k, _)| k)
                        .collect();
                    let (Some(&first), Some(&last)) = (positions.first(), positions.last()) else {
                        continue;
                    };
                    if first + 1 >= last {
                        continue;
                    }
                    for &mid_name in &names[(first + 1)..last] {
                        if let Some(&other_idx) = passive_owner.get(mid_name)
                            && other_idx != idx
                        {
                            let other = &recorder.fills[other_idx];
                            let first_name = names[first];
                            let last_name = names[last];
                            let list = |rows: &[String]| {
                                rows.iter()
                                    .map(|r| format!("`{r}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            };
                            return Err(call.host.fail(
                                &fill.place,
                                format!(
                                    "this `exclude_fill` ({}) spans `{mid_name}`, which the \
                                     `exclude_fill` ({}) at line {} names: a statement with a \
                                     passive row draws one box from `{first_name}` to \
                                     `{last_name}`, which would cover `{mid_name}`'s exclusion",
                                    list(&fill.rows),
                                    list(&other.rows),
                                    call.line(&other.place),
                                ),
                            ));
                        }
                    }
                }
            }
            fill_groups.push(message::FillGroup {
                instances: fill.members.clone(),
                rows: fill.passive_rows.clone(),
                source: Some(format!("{}:{}", inputs.file(), call.line(&fill.place))),
                ..Default::default()
            });
        }
        // Frames side by side stand at the gaps between them, aligned, as
        // Stick's front end writes a diagram's several frames; the rows'
        // one frame has neither.
        let (align, align_links) = match &placing.align {
            Some(FrameAlign::Legacy(value)) if several => {
                (MessageField::some(value_message(value)), Vec::new())
            }
            Some(FrameAlign::Links(links)) if several => (MessageField::none(), links.clone()),
            _ => (MessageField::none(), Vec::new()),
        };
        let declarations = Declarations {
            frames: declared_frames,
            gaps: between.iter().map(sourced_gap).collect(),
            align,
            align_links,
            meets,
            line_ups,
            fill_groups,
            ..Default::default()
        };
        let index: Vec<FrameIndex> = if several {
            placing
                .frames
                .iter()
                .map(|laid| {
                    let place = laid.place.as_ref().map(|p| &p.call);
                    let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
                    FrameIndex {
                        label: laid.name.clone(),
                        name: laid.name.clone(),
                        start: place.map_or(0, |c| bound(c.start)),
                        end: place.map_or(0, |c| bound(c.end)),
                        ..Default::default()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        // With the children's cells and the modules that the circuit's
        // instances name, which its rows of cells place, and the subcells
        // that they place, each its part and its cells, as Stick's rows
        // step places a diagram's (place_rows.rs), none of each for a leaf.
        let mut request = rows_inputs::request(
            inputs.tech().pdk(),
            &declarations,
            inputs.module(),
            recorder.stated(),
        );
        let (resolved_cells, child_interfaces) = inputs
            .resolve_placed_cells(&declarations)
            .map_err(|e| call.fail(e))?;
        request.cells = resolved_cells;
        request.child_interfaces = child_interfaces;
        request.modules = rows_inputs::modules(inputs.package(), inputs.module());
        request.subcells = inputs.subcells().to_vec();
        // Of a capacitor drawn in part, the units that this layout's own
        // rows are to draw, as its part and its subcells' count them.
        request.units = rows_inputs::own_units(inputs.module(), inputs.part(), &request.subcells);
        let stated_meets = recorder.meets.clone();
        drop(framed);
        drop(recorder);
        let found = match rows::messages::place(&request).result {
            Some(place_result::Result::Placed(found)) => found,
            Some(place_result::Result::Problems(problems)) => {
                return Err(call.fail(placement_refusal(&problems, &declarations)));
            }
            None => {
                return Err(call.fail("the rows' placement gave no result, a fault of Ledare's"));
            }
        };
        if let Some(words) = pairs_refusal(layout, &declarations) {
            return Err(call.fail(words));
        }
        let rows = found.rows.as_option().cloned().unwrap_or_default();
        // Each meet's sets as placed, which the drawing checks on the drawn
        // cell, as Stick's expansion writes a diagram's (`Expanded.meets`).
        let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let mut meetings = Vec::new();
        for meet in &stated_meets {
            let a = set_pins(&rows, &all_rows, inputs.module(), &meet.a)
                .map_err(|msg| call.host.fail(&meet.place, msg))?;
            let b = set_pins(&rows, &all_rows, inputs.module(), &meet.b)
                .map_err(|msg| call.host.fail(&meet.place, msg))?;
            for (set, pins) in [(&meet.a, &a), (&meet.b, &b)] {
                if pins.is_empty() {
                    return Err(call.host.fail(
                        &meet.place,
                        format!(
                            "{} has no pins of {:?} as placed, which this `meet` joins",
                            crate::values::half_text(&set.row, set.half),
                            set.net
                        ),
                    ));
                }
            }
            meetings.push(Meeting {
                name: meet.text.clone(),
                net: meet.a.net.clone(),
                a,
                b,
                start: bound(meet.place.call.start),
                end: bound(meet.place.call.end),
                ..Default::default()
            });
        }
        let subcell_rows: Vec<(String, String, Vec<String>)> = {
            let recorder = layout.recorder.borrow();
            let mut out = Vec::new();
            for decl in &recorder.rows {
                for called in &decl.subcells {
                    let owned = inputs
                        .subcell(&called.name)
                        .and_then(|s| s.part.as_option())
                        .map(|p| p.instances.clone())
                        .unwrap_or_default();
                    out.push((decl.name.clone(), called.name.clone(), owned));
                }
            }
            out
        };
        let value = rows_value(&rows, inputs.module(), subcell_rows, eval.heap());
        let checked = all_rows
            .into_iter()
            .map(|(name, frame, native)| statements::Row {
                name,
                frame,
                kind: match native {
                    Native::Cell(CellRow::Transistors(_)) => RowKind::Transistors,
                    Native::Resistors(_) => RowKind::Resistors,
                    Native::Capacitors(_) | Native::CapacitorUnits(_) => RowKind::Capacitors,
                    Native::Diodes(_) => RowKind::Diodes,
                    // Of any other, a row of taps, as stated_metal.rs's
                    // `row_kind` reads it: a row of cells among them, and
                    // an item of no declaration, which no word declares.
                    Native::Cell(CellRow::Taps(_)) | Native::Instances(_) | Native::Other(_) => {
                        RowKind::Taps
                    }
                },
            })
            .collect();
        let mut recorder = layout.recorder.borrow_mut();
        recorder.placed = Some(Placed {
            place: call.place,
            declarations,
            rows,
            checked,
            meetings,
            frames: index,
        });
        Ok(value)
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
