// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Pins: what a free lowering of a stick diagram chose, stated back into
//! the diagram under a switch, so that later builds solve less
//! (stick_format.md, "Pinning the lowering's choices"; decisions/
//! routing.md, "A block's `<block>_stick_pin` states the rooms of vias'
//! cuts and the gaps that its free lowering chose, ...").
//!
//! A pin is one of two forms, by which a run knows its own and nothing
//! else: a join's `cuts = "<way>" if <switch> else None`, and a statement
//! `exact_gap(a, b, <nm>, when = <switch>)`. A run takes its pins out of the
//! text ([`strip`]), which a lowering then draws free, and writes the rooms
//! of vias' cuts and the gaps that it chose back as pins ([`pin`],
//! [`choose::decided`]), through Stick's front end's document, printed as
//! the canonical text. Anything else that names the switch is the
//! designer's, and no run touches it.

pub mod choose;
pub mod joins;

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};

use choices_rust_proto::ledare::stick::DiagramChoices;
use expansion_rust_proto::ledare::stick::Expanded;
use stick_frontend::{
    Binding, Diagnostic, Document, DynamicMessage, Entry, Expr, Formula, Layout, Node, Pdk, Ref,
    Schema, Span, Spanned, Statement, StatementKind, Value, When, WhenTerm, bound_names, derived,
    evaluate, print, read, read_derived,
};

use crate::choose::{Decided, Joins, RoomWhy, Skip, Stated};
use crate::joins::{Cuts, slots};
use pin_report_rust_proto::ledare::stick::pin::{Item, PinReport, item::Kind};

/// The ways that a pin's `cuts` may state.
const WAYS: [&str; 3] = ["one", "two_x", "two_y"];

/// Why a run can't go on: a diagram that doesn't read, with its
/// diagnostics at their places, or a refusal in words.
#[derive(Debug)]
pub enum Refusal {
    /// The diagnostics of a text that doesn't read, of the text named.
    Unread {
        /// What the text is, as its diagnostics name it.
        name: String,
        /// The text.
        text: String,
        /// Its diagnostics.
        diagnostics: Vec<Diagnostic>,
    },
    /// A refusal's words.
    Said(String),
}

impl Refusal {
    /// Its words, each diagnostic at its place in its text.
    pub fn words(&self) -> String {
        match self {
            Refusal::Unread {
                name,
                text,
                diagnostics,
            } => diagnostics.iter().map(|d| d.render(name, text)).collect(),
            Refusal::Said(words) => format!("{words}\n"),
        }
    }
}

/// `text`, named `name`, read with `schema`, or why it doesn't read.
fn read_named(text: &str, name: &str, schema: &Schema) -> Result<Document, Refusal> {
    read(text, schema).map_err(|diagnostics| Refusal::Unread {
        name: name.to_string(),
        text: text.to_string(),
        diagnostics,
    })
}

/// Whether `cuts` is a pin under `switch`, `"<way>" if <switch> else None`;
/// its way where it is.
pub fn pinned_way<'a>(cuts: &'a Cuts, switch: &str) -> Option<&'a str> {
    let Expr::If { test, body, orelse } = &cuts.node.expr else {
        return None;
    };
    match (&test.expr, &body.expr, &orelse.expr) {
        (Expr::Name(name), Expr::Str(way), Expr::None)
            if name == switch && WAYS.contains(&way.as_str()) =>
        {
            Some(way)
        }
        _ => None,
    }
}

/// Whether `statement` is a gap's pin under `switch`,
/// `exact_gap(a, b, <nm>, when = <switch>)`, with no `why` and no other
/// switch.
pub fn is_gap_pin(statement: &Statement, switch: &str) -> bool {
    let StatementKind::ExactGap { length, .. } = &statement.kind else {
        return false;
    };
    let Some(when) = &statement.entry.when else {
        return false;
    };
    matches!(length.node.expr, Expr::Int(_))
        && statement.entry.why.is_none()
        && when.terms.len() == 1
        && !when.terms[0].negated
        && when.terms[0].switch.value == switch
}

/// A node of `expr` at no place: a node that a run writes.
fn node(expr: Expr) -> Node {
    Node {
        expr,
        range: Span::default(),
    }
}

/// A join's pin: `"<way>" if <switch> else None`.
pub fn cuts_pin(switch: &str, way: &str) -> Cuts {
    Formula::new(node(Expr::If {
        test: Box::new(node(Expr::Name(switch.to_string()))),
        body: Box::new(node(Expr::Str(way.to_string()))),
        orelse: Box::new(node(Expr::None)),
    }))
}

/// A gap's pin: `exact_gap(a, b, <nm>, when = <switch>)`.
pub fn gap_pin(switch: &str, a: &str, b: &str, nm: i64) -> Statement {
    let at = Span::default();
    Statement {
        kind: StatementKind::ExactGap {
            a: Ref::new(a.to_string(), at),
            b: Ref::new(b.to_string(), at),
            length: Formula::new(node(Expr::Int(nm))),
        },
        entry: Entry {
            why: None,
            when: Some(When {
                terms: vec![WhenTerm {
                    negated: false,
                    switch: Spanned {
                        value: switch.to_string(),
                        range: at,
                    },
                    range: at,
                }],
                range: at,
            }),
        },
        range: at,
    }
}

/// Each scope's layout of `document`, the block's own first, then each
/// subcell's in the order of the file, with its def's name.
fn scopes_mut(document: &mut Document) -> Vec<(Option<String>, &mut Layout)> {
    let mut found = vec![(None, &mut document.layout)];
    for subcell in &mut document.subcells {
        found.push((Some(subcell.name.value.clone()), &mut subcell.layout));
    }
    found
}

/// The layout of `document`'s scope `subcell`, the block's own where
/// `None`.
fn scope_mut<'a>(document: &'a mut Document, subcell: Option<&str>) -> Option<&'a mut Layout> {
    match subcell {
        None => Some(&mut document.layout),
        Some(name) => document
            .subcells
            .iter_mut()
            .find(|s| s.name.value == name)
            .map(|s| &mut s.layout),
    }
}

/// A diagram's text with a run's pins under a switch taken out.
#[derive(Debug)]
pub struct Stripped {
    /// The canonical text, without the pins.
    pub text: String,
    /// The switch's binding where the pins were all that read it, which the
    /// text then leaves out, as a formula that nothing reads is refused,
    /// with its index among the file's formulas, which a run that writes
    /// pins again writes it back at.
    pub binding: Option<(usize, Binding)>,
    /// How many pins it took out.
    pub removed: u32,
}

/// `document` with every pin under `switch` taken out, in each of its
/// scopes, and how many.
pub fn without_pins(document: &Document, switch: &str) -> (Document, u32) {
    let mut found = document.clone();
    let mut removed = 0;
    for (_, layout) in scopes_mut(&mut found) {
        for mut slot in slots(layout) {
            if slot.cuts().is_some_and(|c| pinned_way(c, switch).is_some()) {
                slot.set_cuts(None);
                removed += 1;
            }
        }
        let before = layout.statements.len();
        layout.statements.retain(|s| !is_gap_pin(s, switch));
        removed += (before - layout.statements.len()) as u32;
    }
    (found, removed)
}

/// Refuses `switch` where the diagram binds it to anything but a formula of
/// the file's top, which a `when` can't name as a switch there, or where a
/// subcell binds a formula of its own of its name, which its `when`s would
/// read instead.
fn check_switch(document: &Document, switch: &str) -> Result<(), Refusal> {
    let formula = document.formulas.iter().any(|b| b.name.value == switch);
    if !formula && bound_names(document).contains(switch) {
        return Err(Refusal::Said(format!(
            "`{switch}` names a thing or a subcell of the diagram, not a formula: give the \
             pins a switch of another name (`--when=`)"
        )));
    }
    if let Some(subcell) = document
        .subcells
        .iter()
        .find(|s| s.formulas.iter().any(|b| b.name.value == switch))
    {
        return Err(Refusal::Said(format!(
            "the subcell `{}` binds a formula `{switch}` of its own, which its pins would read \
             in the stead of the file's: give the pins a switch of another name (`--when=`)",
            subcell.name.value
        )));
    }
    Ok(())
}

/// `text`, named `name`, read with `schema`, without the pins under
/// `switch` (`without_pins`): the canonical text, with the switch's binding
/// left out where only the pins read it.
pub fn strip(text: &str, name: &str, schema: &Schema, switch: &str) -> Result<Stripped, Refusal> {
    let document = read_named(text, name, schema)?;
    check_switch(&document, switch)?;
    let (mut found, removed) = without_pins(&document, switch);
    let kept = print(&found);
    if let Some(index) = found.formulas.iter().position(|b| b.name.value == switch) {
        let binding = found.formulas.remove(index);
        let left = print(&found);
        if read(&left, schema).is_ok() {
            return Ok(Stripped {
                text: left,
                binding: Some((index, binding)),
                removed,
            });
        }
    }
    read_named(&kept, name, schema)?;
    Ok(Stripped {
        text: kept,
        binding: None,
        removed,
    })
}

/// Whether `switch` holds in the variant of `parameters` on `pdk`, of
/// `text`, named `name`: `None` where the diagram binds no formula of that
/// name, which a run binds `True`.
pub fn holds(
    text: &str,
    name: &str,
    schema: &Schema,
    switch: &str,
    parameters: &DynamicMessage,
    pdk: Pdk,
) -> Result<Option<bool>, Refusal> {
    let document = read_named(text, name, schema)?;
    if !document.formulas.iter().any(|b| b.name.value == switch) {
        return Ok(None);
    }
    let values = evaluate(&document, parameters, pdk).map_err(|diagnostics| Refusal::Unread {
        name: name.to_string(),
        text: text.to_string(),
        diagnostics,
    })?;
    let value = values
        .formulas()
        .find(|(n, _)| *n == switch)
        .map(|(_, v)| v.value.clone());
    match value {
        Some(Value::Bool(holds)) => Ok(Some(holds)),
        _ => Err(Refusal::Said(format!(
            "`{switch}` is bound to a formula that isn't a switch, a `Bool`, so `when` can't \
             name it: give the pins a switch of another name (`--when=`)"
        ))),
    }
}

/// A scope's lowering's choices and what its expansion made, as one
/// drawing of the stripped diagram wrote them.
pub struct Chosen {
    /// What the lowering chose, in the diagram's names.
    pub choices: DiagramChoices,
    /// What the expansion made.
    pub expanded: Expanded,
}

/// What a run wrote: the text with its pins, and its report.
#[derive(Debug)]
pub struct Pinned {
    /// The canonical text.
    pub text: String,
    /// What it pinned and what it left to the lowering.
    pub report: PinReport,
}

/// The gap statements of the diagram's own in `layout`, by the labels
/// that they name.
fn stated_gaps(layout: &Layout) -> Vec<Stated> {
    layout
        .statements
        .iter()
        .enumerate()
        .filter_map(|(index, s)| match &s.kind {
            StatementKind::LeastGap { a, b, .. } => Some(Stated {
                index,
                a: a.name.clone(),
                b: b.name.clone(),
                word: "least_gap",
            }),
            StatementKind::ExactGap { a, b, .. } => Some(Stated {
                index,
                a: a.name.clone(),
                b: b.name.clone(),
                word: "exact_gap",
            }),
            _ => None,
        })
        .collect()
}

/// Why an item was left open, before the place of a join that it names is
/// known: none of a pin.
enum Why {
    /// A pin.
    Pinned,
    /// Words.
    Said(String),
    /// A join of its vias, by its slot, then words.
    Join(usize, &'static str),
}

/// A pin or a choice left open, before its place in the written text is
/// known: its scope, its kind, its words where the text there isn't them,
/// why, and where it stands.
struct Pending {
    scope: Option<String>,
    kind: Kind,
    text: String,
    why: Why,
    placed: Placed,
}

/// A skipped or pinned item before its place in the written text is known.
enum Placed {
    /// A join, by its slot in its scope.
    Slot(usize),
    /// A statement, by its index in its scope's statements.
    Statement(usize),
    /// Nowhere.
    Nowhere,
}

/// `stripped`, the canonical text that a lowering drew free, named `name`,
/// with the rooms of vias' cuts and the gaps that each of its scopes'
/// drawings chose, `chosen`, written as pins under `switch`
/// ([`choose::decided`]), and the switch bound where nothing binds it: at
/// `binding`, the binding that stripping took out, where it is given, else
/// `<switch> = True` at the top of the file. `removed` is how many pins
/// stripping took out, which the report says.
pub fn pin(
    stripped: &str,
    name: &str,
    schema: &Schema,
    switch: &str,
    binding: Option<(usize, Binding)>,
    chosen: &[Chosen],
    removed: u32,
) -> Result<Pinned, Refusal> {
    let mut document = read_named(stripped, name, schema)?;
    check_switch(&document, switch)?;
    // The document as drawn, whose scopes' derived sources the drawings'
    // places are of, apart from the one that the pins are written into.
    let drawn = document.clone();
    let mut report = PinReport {
        switch: switch.to_string(),
        stripped: removed,
        ..Default::default()
    };
    // Each scope's items, by its name, to be placed in the written text.
    let mut items: Vec<Pending> = Vec::new();
    let mut seen: BTreeSet<Option<String>> = BTreeSet::new();
    for scope in chosen {
        let subcell = Some(scope.choices.subcell.as_str()).filter(|s| !s.is_empty());
        if !seen.insert(subcell.map(str::to_string)) {
            return Err(Refusal::Said(format!(
                "two drawings' choices of the scope {}",
                subcell.unwrap_or("of the block's own layout")
            )));
        }
        // The text that the drawing's places are of: the diagram itself,
        // where the drawing's derived source is the diagram byte for byte,
        // as of a diagram without subcells or a note, named as the file;
        // else the scope's derived source (stick_format.md, "Subcells").
        let (text, mut places) = if subcell.is_none() && scope.choices.source == name {
            (stripped.to_string(), drawn.clone())
        } else {
            let Some(text) = derived(&drawn, subcell) else {
                return Err(Refusal::Said(format!(
                    "the choices name the subcell `{}`, which the diagram doesn't define",
                    subcell.unwrap_or_default()
                )));
            };
            let places = read_derived(&text, schema).map_err(|diagnostics| Refusal::Unread {
                name: scope.choices.source.clone(),
                text: text.clone(),
                diagnostics,
            })?;
            (text, places)
        };
        let ranges: HashMap<(u32, u32), usize> = slots(&mut places.layout)
            .iter()
            .enumerate()
            .map(|(k, slot)| {
                let range = slot.range();
                ((range.start, range.end), k)
            })
            .collect();
        let layout = scope_mut(&mut document, subcell).expect("the scope that it derived");
        let own_cuts: BTreeSet<usize> = slots(layout)
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.cuts().is_some())
            .map(|(k, _)| k)
            .collect();
        let joins = Joins {
            slots: &ranges,
            own_cuts: &own_cuts,
        };
        let decided = choose::decided(
            &scope.choices,
            &scope.expanded,
            &joins,
            &stated_gaps(layout),
        );
        write(layout, switch, &decided, subcell, &text, &mut items);
        report.rooms += decided.rooms as u32;
        report.stated_rooms += decided.stated_rooms as u32;
        report.stated_gaps += decided
            .skipped
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    Skip::Gap {
                        statement: Some(_),
                        ..
                    }
                )
            })
            .count() as u32;
    }
    let wrote = items.iter().any(|item| matches!(item.why, Why::Pinned));
    // A run that writes no pin would leave out the binding that only an
    // earlier run's pins read, as a formula that nothing reads is refused;
    // the designer's own formula, other than `True`, isn't the run's to
    // drop, as a later run would bind the name `True` and its pins would
    // hold in every variant.
    if !wrote
        && let Some((_, found)) = &binding
        && found.value.expr != Expr::Bool(true)
    {
        return Err(Refusal::Said(format!(
            "{name}: the run has no pin to write under `{switch}`, and the diagram without the \
             earlier pins would lose `{switch}`'s binding, a formula of the designer's that only \
             those pins read, so the diagram is left as it is: take out the pins under \
             `{switch}` and its binding by hand where they should go"
        )));
    }
    if wrote && !document.formulas.iter().any(|b| b.name.value == switch) {
        match binding {
            Some((index, found)) => {
                let index = index.min(document.formulas.len());
                document.formulas.insert(index, found);
            }
            None => {
                document.formulas.insert(
                    0,
                    Binding {
                        name: Spanned {
                            value: switch.to_string(),
                            range: Span::default(),
                        },
                        value: node(Expr::Bool(true)),
                        range: Span::default(),
                    },
                );
                report.bound = format!("{switch} = True");
            }
        }
    }
    let text = print(&document);
    let mut written = read_named(&text, name, schema)?;
    place(&mut written, &text, items, &mut report);
    Ok(Pinned { text, report })
}

/// Writes `decided` into `layout`, the scope `subcell`'s, under `switch`,
/// and adds to `items` each pin and each choice left open, of `text`, the
/// text that the drawing's places are of.
fn write(
    layout: &mut Layout,
    switch: &str,
    decided: &Decided,
    subcell: Option<&str>,
    text: &str,
    items: &mut Vec<Pending>,
) {
    let scope = subcell.map(str::to_string);
    let pending = |kind: Kind, text: String, why: Why, placed: Placed| Pending {
        scope: scope.clone(),
        kind,
        text,
        why,
        placed,
    };
    {
        let mut all = slots(layout);
        for (slot, way) in &decided.cuts {
            all[*slot].set_cuts(Some(cuts_pin(switch, way)));
            items.push(pending(
                Kind::CUTS,
                String::new(),
                Why::Pinned,
                Placed::Slot(*slot),
            ));
        }
    }
    let first = layout.statements.len();
    for (k, gap) in decided.gaps.iter().enumerate() {
        layout
            .statements
            .push(gap_pin(switch, &gap.a, &gap.b, gap.nm));
        let kind = if gap.frames {
            Kind::FRAME_GAP
        } else {
            Kind::GAP
        };
        items.push(pending(
            kind,
            String::new(),
            Why::Pinned,
            Placed::Statement(first + k),
        ));
    }
    for skip in &decided.skipped {
        items.push(match skip {
            Skip::Join { slot, range, why } => pending(
                Kind::CUTS,
                slot.map_or_else(|| slice(text, *range), |_| String::new()),
                Why::Said(why.clone()),
                slot.map_or(Placed::Nowhere, Placed::Slot),
            ),
            Skip::Room { slot, what, why } => pending(
                Kind::ROOM,
                what.clone(),
                match why {
                    RoomWhy::OneCut => Why::Said(
                        "the solve chose one cut's room, which a pin would state as a single \
                         cut that the block accepts, an opt-out of the redundant cuts' rule \
                         that is the designer's to state (`cuts = \"one\"`, with its \
                         exceptions entry)"
                            .to_string(),
                    ),
                    RoomWhy::Join(Some(at)) => Why::Join(*at, "takes no pin"),
                    RoomWhy::Join(None) => Why::Said(
                        "a join of its vias takes no pin, which the skipped joins list".to_string(),
                    ),
                    RoomWhy::Shared(at) => Why::Join(*at, "also makes vias of a room left open"),
                },
                slot.map_or(Placed::Nowhere, Placed::Slot),
            ),
            Skip::Gap {
                a,
                b,
                frames,
                statement,
                why,
            } => pending(
                if *frames { Kind::FRAME_GAP } else { Kind::GAP },
                format!("the gap between {a} and {b}"),
                Why::Said(why.clone()),
                statement.map_or(Placed::Nowhere, Placed::Statement),
            ),
        });
    }
}

/// `text`'s bytes in `range`, on one line: each run of whitespace one
/// space, none after an opening bracket or before a closing one, and a
/// trailing comma before a closing bracket dropped, as a message quotes a
/// call.
fn slice(text: &str, range: (u32, u32)) -> String {
    let (start, end) = (range.0 as usize, range.1 as usize);
    let found = text.get(start.min(end)..end.min(text.len())).unwrap_or("");
    let spaced = found.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut one = String::with_capacity(spaced.len());
    let chars: Vec<char> = spaced.chars().collect();
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        let next = chars.get(k + 1).copied();
        let after = chars.get(k + 2).copied();
        let closing = |c: Option<char>| matches!(c, Some(')' | ']' | '}'));
        if c == ' ' && (one.ends_with(['(', '[', '{']) || closing(next)) {
            k += 1;
            continue;
        }
        if c == ',' && (closing(next) || (next == Some(' ') && closing(after))) {
            k += 1;
            continue;
        }
        one.push(c);
        k += 1;
    }
    one
}

/// The line and the column, each from 1, the column in characters, of the
/// byte `offset` of `text`.
fn line_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let column = before[start..].chars().count() + 1;
    (line as u32, column as u32)
}

/// Each of `items` at its place in `written`, the document read of `text`,
/// the text as written, its words the text there where it has none, and a
/// join that its reason names said by its line, its column and its text;
/// into `report`, the pins and the choices left open apart.
fn place(written: &mut Document, text: &str, items: Vec<Pending>, report: &mut PinReport) {
    type Ranges = Vec<(u32, u32)>;
    let mut scopes: HashMap<Option<String>, (Ranges, Ranges)> = HashMap::new();
    for (scope, layout) in scopes_mut(written) {
        let joins = slots(layout)
            .iter()
            .map(|s| (s.range().start, s.range().end))
            .collect();
        let statements = layout
            .statements
            .iter()
            .map(|s| (s.range.start, s.range.end))
            .collect();
        scopes.insert(scope, (joins, statements));
    }
    for pending in items {
        let (joins, statements) = &scopes[&pending.scope];
        let mut item = Item {
            kind: pending.kind.into(),
            scope: pending.scope.clone().unwrap_or_default(),
            text: pending.text,
            ..Default::default()
        };
        let range = match pending.placed {
            Placed::Slot(slot) => joins.get(slot).copied(),
            Placed::Statement(index) => statements.get(index).copied(),
            Placed::Nowhere => None,
        };
        if let Some(range) = range {
            let (line, column) = line_column(text, range.0 as usize);
            item.line = line;
            item.column = column;
            if item.text.is_empty() {
                item.text = slice(text, range);
            }
        }
        match pending.why {
            Why::Pinned => {
                report.pinned.push(item);
                continue;
            }
            Why::Said(why) => item.why = why,
            Why::Join(slot, then) => {
                item.why = match joins.get(slot) {
                    Some(range) => {
                        let (line, column) = line_column(text, range.0 as usize);
                        format!(
                            "its via's join at {line}:{column}, {}, {then}",
                            slice(text, *range)
                        )
                    }
                    None => format!("a join of its vias {then}"),
                };
            }
        }
        report.skipped.push(item);
    }
}

/// The report's words, as a run prints them: what it pinned and what it
/// left to the lowering, each at its line and column of `name`.
pub fn words(report: &PinReport, name: &str) -> String {
    let mut said = String::new();
    let at = |item: &Item| {
        if item.line == 0 {
            format!("{name}: ")
        } else {
            format!("{name}:{}:{}: ", item.line, item.column)
        }
    };
    let scope = |item: &Item| {
        if item.scope.is_empty() {
            String::new()
        } else {
            format!(" (in {})", item.scope)
        }
    };
    let count = |kind: Kind| {
        report
            .pinned
            .iter()
            .filter(|i| i.kind.as_known() == Some(kind))
            .count()
    };
    said.push_str(&format!(
        "Pinned under `{}`: {} rooms of vias' cuts on {} joins, {} gaps between bands and {} \
         between frames.\n",
        report.switch,
        report.rooms,
        count(Kind::CUTS),
        count(Kind::GAP),
        count(Kind::FRAME_GAP)
    ));
    if !report.bound.is_empty() {
        said.push_str(&format!(
            "Bound the switch at the top of the file: `{}`.\n",
            report.bound
        ));
    }
    for item in &report.pinned {
        said.push_str(&format!("  {}{}{}\n", at(item), item.text, scope(item)));
    }
    if report.stated_rooms > 0 {
        said.push_str(&format!(
            "Left to the diagram's statements: {} rooms of vias' cuts.\n",
            report.stated_rooms
        ));
    }
    if !report.skipped.is_empty() {
        said.push_str(&format!(
            "Left to the lowering: {} choices.\n",
            report.skipped.len()
        ));
        for item in &report.skipped {
            said.push_str(&format!(
                "  {}{}{}: {}\n",
                at(item),
                item.text,
                scope(item),
                item.why
            ));
        }
    }
    said
}
