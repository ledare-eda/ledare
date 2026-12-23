// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Printing: a [`Document`]'s canonical text (stick_format.md, "Formatting").
//!
//! The document becomes a tree of calls, lists, dicts and formulas, each of
//! which is printed on one line where it fits in [`WIDTH`] characters, and
//! else broken after its opening bracket, one element per line with a
//! trailing comma. `layout` and `frame` are always broken, and so are the
//! lists `frames`, `columns`, `rows`, `straps`, `symmetry` and `statements`.
//!
//! A formula is printed as the crate `formulas` prints it
//! (`formulas::print`), on the same lines. A string is written as JSON writes
//! it, on one line however long; but a `why`, prose, that doesn't fit on its
//! line or holds a paragraph break is a `"""` block wrapped at its words,
//! where reading the block back gives the string exactly, by the rule that
//! benches and specs share (ledare/file_format/prose).

use formulas::print::{Page, quote};
use prose_blocks::{Lines, wrap_safe};
use reference_kinds::Kind as Circuit;

use crate::document::*;

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;

/// The lines' width, in characters, that a call, list or dict is broken to
/// fit, and a `why`'s block is wrapped to. Any other string is never broken,
/// nor a `why` that no block writes exactly, and a line may be longer for it.
pub const WIDTH: usize = 100;

const INDENT: &str = "    ";

/// The lines that a `why`'s block is laid out to.
const LINES: Lines = Lines {
    width: WIDTH,
    step: INDENT,
};

/// The page that a formula is broken on.
const PAGE: Page = Page {
    width: WIDTH,
    step: INDENT,
};

/// The canonical text of `document`: its file comment, its note, its formulas,
/// its subcells, each with two blank lines around it, then its layout.
pub fn print(document: &Document) -> String {
    let mut lines = Vec::new();
    if let Some(note) = &document.note {
        lines.extend(note_lines(&note.value, ""));
        lines.push(String::new());
    }
    lines.extend(bindings(&document.formulas, ""));
    if !document.formulas.is_empty() {
        lines.push(String::new());
    }
    for subcell in &document.subcells {
        // Two blank lines before a `def`, and after it.
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        if !lines.is_empty() {
            lines.extend([String::new(), String::new()]);
        }
        lines.push(format!("def {}():", subcell.name.value));
        if let Some(note) = &subcell.note {
            lines.extend(note_lines(&note.value, INDENT));
        }
        lines.extend(bindings(&subcell.formulas, INDENT));
        if !subcell.formulas.is_empty() {
            lines.push(String::new());
        }
        lines.extend(fmt(&layout(&subcell.layout), INDENT, "return ", "", true));
        lines.extend([String::new(), String::new()]);
    }
    lines.extend(fmt(&layout(&document.layout), "", "", "", true));
    let mut text = lines.join("\n");
    text.push('\n');
    file_format::with_file_comment(&document.file_comment, text)
}

/// The derived source of `document`'s scope `subcell`, or of its own layout
/// where `None`: the scope printed alone as a whole diagram, without the file
/// comment, notes or subcells, the top-level formulas that it reads first,
/// transitively and in the order of the file (its `globals`), then its own
/// formulas, then its layout, which keeps its calls of the subcells that
/// it places (stick_format.md, "Subcells"). Its text depends on the scope
/// and those formulas alone, so an edit elsewhere in the file, a note's
/// among them, leaves it as it is. A subcell's own name that is one of its
/// globals would print as one name twice, which the front end refuses
/// (`parts::check_tree`). `None` where `document` has no such subcell.
pub fn derived(document: &Document, subcell: Option<&str>) -> Option<String> {
    let (globals, own, layout) = match subcell {
        Some(name) => {
            let found = document.subcell(name)?;
            (&found.globals, &found.formulas[..], &found.layout)
        }
        None => (&document.globals, &[][..], &document.layout),
    };
    let formulas = document
        .formulas
        .iter()
        .filter(|b| globals.contains(&b.name.value))
        .chain(own)
        .cloned()
        .collect();
    Some(print(&Document {
        schema: document.schema.clone(),
        file_comment: Vec::new(),
        note: None,
        formulas,
        subcells: Vec::new(),
        layout: layout.clone(),
        globals: Vec::new(),
    }))
}

/// A note's lines, a docstring's, at `indent`: `"""..."""` on one line
/// where it fits and reads back as itself, else a block of prose as a
/// `why`'s, else, where no block reads back as it, `"..."`.
fn note_lines(value: &str, indent: &str) -> Vec<String> {
    let quotes = "\"\"\"";
    if !wrap_safe(value) {
        return vec![format!("{indent}{}", quote(value))];
    }
    let one = format!("{indent}{quotes}{value}{quotes}");
    if !value.contains("\n\n") && !value.ends_with('"') && width(&one) <= WIDTH {
        return vec![one];
    }
    LINES.block(value, indent, "", "")
}

/// The lines of `bindings`, `name = formula`, at `indent`.
fn bindings(written: &[Binding], indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for binding in written {
        let prefix = format!("{} = ", binding.name.value);
        lines.extend(fmt(
            &P::Formula(binding.value.clone()),
            indent,
            &prefix,
            "",
            false,
        ));
    }
    lines
}

/// What the printer lays out.
enum P {
    /// `label := word(args, keyword = value)`.
    Call {
        label: Option<String>,
        word: &'static str,
        args: Vec<P>,
        keywords: Vec<(&'static str, P)>,
    },
    /// `[items]`, broken even where it fits if `force`.
    List { items: Vec<P>, force: bool },
    /// `{key: value}`.
    Dict(Vec<(String, P)>),
    /// A formula.
    Formula(Node),
    /// A name or a literal, which is never broken.
    Text(String),
    /// A `why`'s value: `"..."`, or a `"""` block where it is wrap-safe and
    /// doesn't fit on its line or holds a paragraph break.
    Prose(String),
}

fn width(line: &str) -> usize {
    line.chars().count()
}

/// Whether `p` holds a `why` whose block is of paragraphs, which no line
/// holds: so `p` is broken, as is everything that holds it.
fn paragraphs(p: &P) -> bool {
    match p {
        P::Call { args, keywords, .. } => {
            args.iter().any(paragraphs) || keywords.iter().any(|(_, value)| paragraphs(value))
        }
        P::List { items, .. } => items.iter().any(paragraphs),
        P::Dict(entries) => entries.iter().any(|(_, value)| paragraphs(value)),
        P::Prose(value) => wrap_safe(value) && value.contains("\n\n"),
        P::Formula(_) | P::Text(_) => false,
    }
}

/// `p`'s lines at `indent`, after `prefix` and before `suffix`.
fn fmt(p: &P, indent: &str, prefix: &str, suffix: &str, force: bool) -> Vec<String> {
    let force = force
        || matches!(p, P::Call { word, .. } if *word == "layout" || *word == "frame")
        || matches!(p, P::List { force: true, .. })
        || paragraphs(p);
    let one = format!("{indent}{prefix}{}{suffix}", flat(p));
    if !force && width(&one) <= WIDTH {
        return vec![one];
    }
    let inner = format!("{indent}{INDENT}");
    match p {
        P::Call {
            label: Some(label),
            word,
            args,
            keywords,
        } => {
            let prefix = format!("{prefix}{label} := ");
            let mut lines = vec![format!("{indent}{prefix}{word}(")];
            lines.extend(call_lines(args, keywords, &inner));
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        P::Call {
            label: None,
            word,
            args,
            keywords,
        } => {
            let mut lines = vec![format!("{indent}{prefix}{word}(")];
            lines.extend(call_lines(args, keywords, &inner));
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        P::List { items, .. } => {
            let mut lines = vec![format!("{indent}{prefix}[")];
            for item in items {
                lines.extend(fmt(item, &inner, "", ",", false));
            }
            lines.push(format!("{indent}]{suffix}"));
            lines
        }
        P::Dict(entries) => {
            let mut lines = vec![format!("{indent}{prefix}{{")];
            for (key, value) in entries {
                lines.extend(fmt(value, &inner, &format!("{key}: "), ",", false));
            }
            lines.push(format!("{indent}}}{suffix}"));
            lines
        }
        // A formula that doesn't fit on its line, which nothing forces.
        P::Formula(node) => formulas::print::lines(node, PAGE, indent, prefix, suffix),
        // A `why` that doesn't fit on its line or holds a paragraph break,
        // where its block reads back as it.
        P::Prose(value) if wrap_safe(value) => LINES.block(value, indent, prefix, suffix),
        P::Text(_) | P::Prose(_) => vec![one],
    }
}

fn call_lines(args: &[P], keywords: &[(&'static str, P)], inner: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for arg in args {
        lines.extend(fmt(arg, inner, "", ",", false));
    }
    for (name, value) in keywords {
        lines.extend(fmt(value, inner, &format!("{name} = "), ",", false));
    }
    lines
}

/// `p` on one line.
fn flat(p: &P) -> String {
    match p {
        P::Call {
            label,
            word,
            args,
            keywords,
        } => {
            let mut parts: Vec<String> = args.iter().map(flat).collect();
            parts.extend(
                keywords
                    .iter()
                    .map(|(name, value)| format!("{name} = {}", flat(value))),
            );
            let call = format!("{word}({})", parts.join(", "));
            match label {
                Some(label) => format!("{label} := {call}"),
                None => call,
            }
        }
        P::List { items, .. } => {
            format!(
                "[{}]",
                items.iter().map(flat).collect::<Vec<_>>().join(", ")
            )
        }
        P::Dict(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| format!("{key}: {}", flat(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        P::Formula(node) => formulas::print::text(node),
        P::Text(text) => text.clone(),
        P::Prose(value) => quote(value),
    }
}

fn name<K>(reference: &Ref<K>) -> P {
    P::Text(reference.name.clone())
}

fn string(value: &Spanned<String>) -> P {
    P::Text(quote(&value.value))
}

fn call(word: &'static str, args: Vec<P>, keywords: Vec<(&'static str, P)>) -> P {
    P::Call {
        label: None,
        word,
        args,
        keywords,
    }
}

fn labelled(label: &Option<Spanned<String>>, p: P) -> P {
    match p {
        P::Call {
            word,
            args,
            keywords,
            ..
        } => P::Call {
            label: label.as_ref().map(|label| label.value.clone()),
            word,
            args,
            keywords,
        },
        other => other,
    }
}

fn list(items: Vec<P>, force: bool) -> P {
    P::List { items, force }
}

/// Keywords, and `why` and `when` after them.
struct Keywords(Vec<(&'static str, P)>);

impl Keywords {
    fn new() -> Keywords {
        Keywords(Vec::new())
    }

    fn formula<T>(mut self, name: &'static str, value: &Option<Formula<T>>) -> Keywords {
        if let Some(value) = value {
            self.0.push((name, P::Formula(value.node.clone())));
        }
        self
    }

    fn required<T>(mut self, name: &'static str, value: &Formula<T>) -> Keywords {
        self.0.push((name, P::Formula(value.node.clone())));
        self
    }

    fn p(mut self, name: &'static str, value: Option<P>) -> Keywords {
        if let Some(value) = value {
            self.0.push((name, value));
        }
        self
    }

    /// A list of entries, left out where empty.
    fn entries(mut self, name: &'static str, items: Vec<P>, force: bool) -> Keywords {
        if !items.is_empty() {
            self.0.push((name, list(items, force)));
        }
        self
    }

    fn entry(mut self, entry: &Entry) -> Vec<(&'static str, P)> {
        if let Some(why) = &entry.why {
            self.0.push(("why", P::Prose(why.value.clone())));
        }
        if let Some(when) = &entry.when {
            self.0.push(("when", P::Formula(when.node())));
        }
        self.0
    }

    fn done(self) -> Vec<(&'static str, P)> {
        self.0
    }
}

fn layout(layout: &Layout) -> P {
    let frames = layout
        .frames
        .iter()
        .map(|frame| labelled(&frame.label, self::frame(&frame.thing)))
        .collect();
    call(
        "layout",
        Vec::new(),
        Keywords::new()
            .p("interface", layout.interface.as_ref().map(interface))
            .p("frames", Some(list(frames, true)))
            .formula("align", &layout.align)
            .entries("straps", layout.straps.iter().map(strap).collect(), true)
            .entries(
                "statements",
                layout.statements.iter().map(statement).collect(),
                true,
            )
            .done(),
    )
}

fn interface(iface: &Interface) -> P {
    let exports: Vec<P> = iface.ports.iter().map(port_entry).collect();
    let landmarks = (!iface.landmarks.is_empty()).then(|| {
        P::Dict(
            iface
                .landmarks
                .iter()
                .map(|(k, v)| (quote(&k.value), line_expr(v)))
                .collect(),
        )
    });
    let guarantees: Vec<P> = iface.guarantees.iter().map(guarantee_decl).collect();
    let requires: Vec<P> = iface
        .requires_from_parent
        .iter()
        .map(connect_decl)
        .collect();
    call(
        "interface",
        Vec::new(),
        Keywords::new()
            .p("exports", Some(list(exports, true)))
            .p("landmarks", landmarks)
            .entries("guarantees", guarantees, true)
            .entries("requires_from_parent", requires, true)
            .done(),
    )
}

fn port_entry(entry: &PortEntry) -> P {
    match entry {
        PortEntry::Port(port) => port_decl(port),
        PortEntry::Forward(fwd) => call(
            "forward",
            vec![named(Circuit::PartPort, &fwd.pin)],
            Keywords::new().entry(&fwd.entry),
        ),
        PortEntry::ForwardGroup(fg) => {
            let without = (!fg.without.is_empty())
                .then(|| list(fg.without.iter().map(string).collect(), false));
            call(
                "forward_group",
                vec![named(Circuit::Part, &fg.instance), string(&fg.group)],
                Keywords::new().p("without", without).entry(&fg.entry),
            )
        }
    }
}

fn port_decl(port: &PortDecl) -> P {
    match &port.body {
        PortBody::Single(access) => call(
            "expose",
            vec![named(port.of.kind(), &port.name), access_expr(access)],
            Keywords::new().entry(&port.entry),
        ),
        PortBody::Pins {
            pins,
            optional_pins,
            ..
        } => {
            let dict = P::Dict(
                pins.iter()
                    .map(|(k, v)| (quote(&k.value), access_expr(v)))
                    .collect(),
            );
            let optional = (!optional_pins.is_empty())
                .then(|| list(optional_pins.iter().map(string).collect(), false));
            call(
                "expose",
                vec![named(port.of.kind(), &port.name)],
                Keywords::new()
                    .p("pins", Some(dict))
                    .p("optional_pins", optional)
                    .entry(&port.entry),
            )
        }
    }
}

fn pin_entry(pin: &PinEntry) -> P {
    call(
        "pin",
        vec![P::Text(pin.kind.written(&pin.name()))],
        Keywords::new()
            .p("key", pin.pin_key.as_ref().map(string))
            .done(),
    )
}

fn access_expr(expr: &AccessExpr) -> P {
    match expr {
        AccessExpr::Run(r) => name(r),
        AccessExpr::EdgePart { run, edge, .. } => {
            call("edge_part", vec![name(run), f(edge)], Vec::new())
        }
        AccessExpr::RunAtEnd { run, edge, .. } => {
            call("run_at_end", vec![name(run), f(edge)], Vec::new())
        }
        AccessExpr::BetweenJoins {
            run, first, last, ..
        } => call(
            "between_joins",
            vec![name(run), join_endpoint(first), join_endpoint(last)],
            Vec::new(),
        ),
        AccessExpr::Pin { pin, .. } => pin_entry(pin),
        AccessExpr::ContactSet(set) => contact_set(set),
        AccessExpr::Union { items, .. } => {
            call("union", items.iter().map(access_expr).collect(), Vec::new())
        }
    }
}

fn join_endpoint(end: &JoinEndpoint) -> P {
    match end {
        JoinEndpoint::Label(r) => name(r),
        JoinEndpoint::ContactSet(set) => contact_set(set),
        JoinEndpoint::Contacts {
            of, parts, pins, ..
        } => {
            let mut kw = Keywords::new();
            if let Some((word, value)) = pin_filter(pins) {
                kw = kw.p(word, Some(value));
            }
            self::parts(call("contacts", vec![contacts_of(of)], kw.done()), parts)
        }
        JoinEndpoint::Gate { of, parts, .. } => {
            self::parts(call("gate", vec![self::of(of)], Vec::new()), parts)
        }
    }
}

fn midline_source(source: &MidlineSource) -> P {
    match source {
        MidlineSource::Conductor(r) => name(r),
        MidlineSource::Pin { pin, .. } => pin_entry(pin),
        MidlineSource::ContactSet(set) => contact_set(set),
    }
}

fn line_expr(expr: &LineExpr) -> P {
    match expr {
        LineExpr::Axis { mirror, .. } => call("axis", vec![name(mirror)], Vec::new()),
        LineExpr::Midline { first, second, .. } => {
            let mut args = vec![midline_source(first)];
            if let Some(sec) = second {
                args.push(midline_source(sec));
            }
            call("midline", args, Vec::new())
        }
        LineExpr::Landmark { name, .. } => call("landmark", vec![string(name)], Vec::new()),
        LineExpr::LandmarkOf { target, name, .. } => {
            let t = match target {
                LandmarkTarget::Instance(s) => named(Circuit::Part, s),
                LandmarkTarget::Row(r) => self::name(r),
            };
            call("landmark_of", vec![t, string(name)], Vec::new())
        }
    }
}

fn line_at_call(spec: &LineAtSpec, entry: &Entry) -> P {
    call(
        "line_at",
        vec![line_expr(&spec.line)],
        Keywords::new()
            .p(spec.coord.word(), Some(f(&spec.value)))
            .entry(entry),
    )
}

fn guarantee_decl(g: &GuaranteeDecl) -> P {
    match &g.kind {
        GuaranteeKind::Abut { edges } => call(
            "abut",
            edges.iter().map(f).collect(),
            Keywords::new().entry(&g.entry),
        ),
        GuaranteeKind::LineAt(spec) => line_at_call(spec, &g.entry),
        GuaranteeKind::Continuable {
            of,
            port,
            pin_key,
            along,
            to,
        } => {
            let mut kw = Keywords::new();
            if let Some(key) = pin_key {
                kw = kw.p("key", Some(string(key)));
            }
            if let Some(along) = along {
                kw = kw.p("along", Some(access_expr(along)));
            }
            call(
                "continuable",
                vec![named(of.kind(), port)],
                kw.formula("to", to).entry(&g.entry),
            )
        }
        GuaranteeKind::Reaches {
            of,
            port,
            to,
            pin_key,
            along,
        } => {
            let mut kw = Keywords::new().p("to", Some(f(to)));
            if let Some(key) = pin_key {
                kw = kw.p("key", Some(string(key)));
            }
            if let Some(along) = along {
                kw = kw.p("along", Some(access_expr(along)));
            }
            call("reaches", vec![named(of.kind(), port)], kw.entry(&g.entry))
        }
        GuaranteeKind::ReachesGroup { group, to } => call(
            "reaches",
            vec![named(Circuit::PortGroup, group)],
            Keywords::new().p("to", Some(f(to))).entry(&g.entry),
        ),
    }
}

fn connect_decl(c: &ConnectDecl) -> P {
    let kw = match &c.kind {
        ConnectKind::AllOf { pins, .. } => Keywords::new().p(
            "all_of",
            Some(list(pins.iter().map(string).collect(), false)),
        ),
        ConnectKind::AnyOf { pins, .. } => Keywords::new().p(
            "any_of",
            Some(list(pins.iter().map(string).collect(), false)),
        ),
        ConnectKind::AllPins { .. } => {
            Keywords::new().p("all_pins", Some(P::Text("True".to_string())))
        }
    };
    call(
        "connect",
        vec![named(Circuit::OwnPort, &c.port)],
        kw.entry(&c.entry),
    )
}

fn frame(frame: &Frame) -> P {
    let columns = frame
        .columns
        .iter()
        .map(|entry| match entry {
            ColumnsEntry::Column(column) => labelled(&column.label, self::column(&column.thing)),
            ColumnsEntry::LeftEnd(ends) => call(
                "left_end",
                ends.bands.iter().map(name).collect(),
                Keywords::new().entry(&ends.entry),
            ),
            ColumnsEntry::RightEnd(ends) => call(
                "right_end",
                ends.bands.iter().map(name).collect(),
                Keywords::new().entry(&ends.entry),
            ),
        })
        .collect();
    let rows = frame
        .rows
        .iter()
        .map(|entry| match entry {
            RowsEntry::Row(row) => labelled(&row.label, self::row(&row.thing)),
            RowsEntry::Resistors(row) => labelled(&row.label, resistors(&row.thing)),
            RowsEntry::Capacitors(row) => labelled(&row.label, capacitors(&row.thing)),
            RowsEntry::CapacitorUnits(row) => labelled(&row.label, capacitor_units(&row.thing)),
            RowsEntry::Diodes(row) => labelled(&row.label, diodes(&row.thing)),
            RowsEntry::Cells(row) => labelled(&row.label, cells(&row.thing)),
            RowsEntry::Rail(rail) => labelled(&rail.label, self::rail(&rail.thing)),
            RowsEntry::Track(track) => labelled(&track.label, self::track(&track.thing)),
        })
        .collect();
    call(
        "frame",
        Vec::new(),
        Keywords::new()
            .p("columns", Some(list(columns, true)))
            .p("rows", Some(list(rows, true)))
            .entries("straps", frame.straps.iter().map(strap).collect(), true)
            .entries(
                "symmetry",
                frame.symmetry.iter().map(symmetry).collect(),
                true,
            )
            .entry(&frame.entry),
    )
}

fn column(column: &Column) -> P {
    call(
        "column",
        vec![named(Circuit::Net, &column.net)],
        Keywords::new()
            .p("centred_on", column.centred_on.as_ref().map(contact_set))
            .formula("layer", &column.layer)
            .formula("min_width", &column.width)
            .entries(
                "unordered",
                column.unordered.iter().map(name).collect(),
                false,
            )
            .formula("to", &column.to)
            .entry(&column.entry),
    )
}

fn tracks(tracks: &[Labelled<Track>]) -> Vec<P> {
    tracks
        .iter()
        .map(|track| labelled(&track.label, self::track(&track.thing)))
        .collect()
}

fn row(row: &Row) -> P {
    call(
        "row",
        vec![P::Formula(row.pattern.node.clone())],
        Keywords::new()
            .entries("above", tracks(&row.above), false)
            .entries("below", tracks(&row.below), false)
            .required("sd", &row.sd)
            .formula("dummies", &row.dummies)
            .formula("butted", &row.butted)
            .entry(&row.entry),
    )
}

fn resistors(row: &Resistors) -> P {
    call(
        "resistors",
        vec![
            P::Formula(row.pattern.node.clone()),
            labelled(&row.body.label, rail(&row.body.thing)),
        ],
        Keywords::new()
            .required("tap", &row.tap)
            .p("turned", row.turned.as_ref().map(turned))
            .entry(&row.entry),
    )
}

/// A row's `turned` as written: a list as a list, a dict as a dict.
fn turned(turned: &Turned) -> P {
    match turned {
        Turned::Halves(formula) => P::Formula(formula.node.clone()),
        Turned::Angles { turns, .. } => P::Dict(
            turns
                .iter()
                .map(|(name, angle)| {
                    (
                        Circuit::Part.written(&name.value),
                        P::Formula(angle.node.clone()),
                    )
                })
                .collect(),
        ),
    }
}

fn capacitors(row: &Capacitors) -> P {
    call(
        "capacitors",
        vec![P::Formula(row.pattern.node.clone())],
        Keywords::new()
            .required("contacts", &row.contacts)
            .p("turned", row.turned.as_ref().map(turned))
            .entry(&row.entry),
    )
}

fn capacitor_units(row: &CapacitorUnits) -> P {
    call(
        "capacitor_units",
        vec![P::Formula(row.pattern.node.clone())],
        Keywords::new()
            .required("legs", &row.legs)
            .p("turned", row.turned.as_ref().map(turned))
            .entry(&row.entry),
    )
}

fn diodes(row: &Diodes) -> P {
    call(
        "diodes",
        vec![
            P::Formula(row.pattern.node.clone()),
            labelled(&row.body.label, rail(&row.body.thing)),
        ],
        Keywords::new().entry(&row.entry),
    )
}

fn cells(row: &Cells) -> P {
    let (word, of, keywords) = match &row.of {
        CellsOf::Pattern {
            pattern,
            mirrored,
            turned,
        } => (
            "cells",
            f(pattern),
            Keywords::new()
                .formula("mirrored", mirrored)
                .p("turned", turned.as_ref().map(self::turned)),
        ),
        CellsOf::One {
            child,
            mirrored,
            turned,
        } => (
            "cell",
            match child {
                Child::Part(name) => named(Circuit::Part, name),
                Child::Subcell(name) => P::Text(format!("{}()", name.value)),
            },
            Keywords::new()
                .formula("mirrored", mirrored)
                .formula("turned", turned),
        ),
    };
    call(
        word,
        vec![of],
        keywords
            .entries("above", tracks(&row.above), false)
            .entries("below", tracks(&row.below), false)
            .entry(&row.entry),
    )
}

fn via<K>(via: &Labelled<Via<K>>) -> P {
    labelled(
        &via.label,
        call(
            "via",
            vec![name(&via.thing.column)],
            Keywords::new().formula("cuts", &via.thing.cuts).done(),
        ),
    )
}

fn half(half: &Half) -> P {
    let word = match half.side {
        Side::Left => "left",
        Side::Right => "right",
    };
    call(word, vec![name(&half.row)], Vec::new())
}

fn of(of: &Of) -> P {
    match of {
        Of::Row(row) => name(row),
        Of::Half(half) => self::half(half),
    }
}

fn contacts_of(of: &ContactsOf) -> P {
    match of {
        ContactsOf::Whole(whole) => name(whole),
        ContactsOf::Half(half) => self::half(half),
    }
}

fn pin_filter(filter: &Option<PinFilter>) -> Option<(&'static str, P)> {
    let filter = filter.as_ref()?;
    let value = match &filter.key {
        Some(key) => string(key),
        None => list(
            filter
                .sorted_pins()
                .into_iter()
                .map(|p| match &p.pin_key {
                    None => P::Text(p.kind.written(&p.name())),
                    Some(_) => pin_entry(p),
                })
                .collect(),
            false,
        ),
    };
    Some((filter.kind.word(), value))
}

fn contacts<O>(contacts: &Contacts<O>, of: impl Fn(&O) -> P) -> P {
    let mut kw = Keywords::new();
    if let Some((word, value)) = pin_filter(&contacts.pins) {
        kw = kw.p(word, Some(value));
    }
    labelled(
        &contacts.label,
        parts(
            call(
                "contacts",
                vec![of(&contacts.of)],
                kw.formula("cuts", &contacts.cuts)
                    .formula("continues", &contacts.continues)
                    .done(),
            ),
            &contacts.parts,
        ),
    )
}

fn gate(gate: &Gate) -> P {
    labelled(
        &gate.label,
        parts(
            call(
                "gate",
                vec![of(&gate.of)],
                Keywords::new()
                    .formula("cuts", &gate.cuts)
                    .formula("head_cuts", &gate.head_cuts)
                    .done(),
            ),
            &gate.parts,
        ),
    )
}

fn contact_set(set: &ContactSet) -> P {
    let mut kw = Keywords::new();
    if let Some((word, value)) = pin_filter(&set.pins) {
        kw = kw.p(word, Some(value));
    }
    parts(
        call(
            "contact_set",
            vec![contacts_of(&set.of), named(Circuit::Net, &set.net)],
            kw.done(),
        ),
        &set.parts,
    )
}

/// `set` with the words of `parts` around it, the innermost first.
fn parts(set: P, parts: &[Part]) -> P {
    let mut printed = set;
    for part in parts {
        let mut args = vec![printed];
        args.extend(part.n.as_ref().map(f));
        printed = call(part.end.word(), args, Vec::new());
    }
    printed
}

fn rail(rail: &Rail) -> P {
    let mut args = vec![named(Circuit::Net, &rail.net)];
    args.extend(rail.joins.iter().map(|join| match join {
        RailJoin::Column(column) => name(column),
        RailJoin::Via(via) => self::via(via),
        RailJoin::Contacts(set) => contacts(set, of),
        RailJoin::Gate(set) => gate(set),
    }));
    call(
        "rail",
        args,
        Keywords::new()
            .formula("contact_rows", &rail.contact_rows)
            .formula("width", &rail.width)
            .p("ring", rail.ring.as_ref().map(name))
            .formula("cuts", &rail.cuts)
            .formula("to", &rail.to)
            .entry(&rail.entry),
    )
}

fn track(track: &Track) -> P {
    call(
        "track",
        track
            .wires
            .iter()
            .map(|wire| labelled(&wire.label, self::wire(&wire.thing)))
            .collect(),
        Keywords::new().entry(&track.entry),
    )
}

fn items<J>(items: &[Item<J>], each: impl Fn(&J) -> P) -> Vec<P> {
    let among = |group: &Group<J>| {
        let joins = group.joins.iter().map(&each).collect();
        call("among", joins, Vec::new())
    };
    items
        .iter()
        .map(|item| match item {
            Item::One(join) => each(join),
            Item::Among(group) => among(group),
            Item::InOrder(list) => {
                let items = (list.items.iter())
                    .map(|item| match item {
                        InOrderItem::One(join) => each(join),
                        InOrderItem::Among(group) => among(group),
                    })
                    .collect();
                call("in_order", items, Vec::new())
            }
        })
        .collect()
}

fn join(join: &Join) -> P {
    match join {
        Join::Column(column) => name(column),
        Join::Via(via) => self::via(via),
        Join::Contacts(set) => contacts(set, contacts_of),
        Join::Gate(gate) => self::gate(gate),
        Join::End(side, _) => {
            let side = if *side == Side::Left { "left" } else { "right" };
            call("free_end", vec![P::Text(format!("\"{side}\""))], Vec::new())
        }
    }
}

fn wire(wire: &Wire) -> P {
    let mut args = vec![named(Circuit::Net, &wire.net)];
    args.extend(items(&wire.joins, join));
    call(
        "wire",
        args,
        Keywords::new()
            .formula("layer", &wire.layer)
            .formula("cuts", &wire.cuts)
            .formula("to", &wire.to)
            .entry(&wire.entry),
    )
}

fn strap(strap: &Strap) -> P {
    let mut args = vec![named(Circuit::Net, &strap.net)];
    args.extend(items(&strap.joins, |join| match join {
        StrapJoin::Name(thing) => name(thing),
        StrapJoin::Via(via) => self::via(via),
        StrapJoin::Contacts(set) => contacts(set, contacts_of),
        StrapJoin::Gate(gate) => self::gate(gate),
    }));
    labelled(
        &strap.label,
        call(
            "strap",
            args,
            Keywords::new()
                .formula("layer", &strap.layer)
                .formula("cuts", &strap.cuts)
                .formula("min_width", &strap.width)
                .entry(&strap.entry),
        ),
    )
}

fn nets(nets: &Nets) -> Option<P> {
    match nets {
        Nets::Pairs(pairs) => (!pairs.is_empty()).then(|| {
            P::Dict(
                pairs
                    .iter()
                    .map(|(a, b)| (Circuit::Net.written(&a.value), named(Circuit::Net, b)))
                    .collect(),
            )
        }),
        Nets::Schematic(_) => Some(call("schematic", Vec::new(), Vec::new())),
    }
}

fn columns(columns: &[(Ref<kinds::Column>, Ref<kinds::Column>)]) -> Option<P> {
    (!columns.is_empty()).then(|| {
        P::Dict(
            columns
                .iter()
                .map(|(a, b)| (a.name.clone(), name(b)))
                .collect(),
        )
    })
}

fn within(within: &Option<Within>) -> Option<P> {
    within
        .as_ref()
        .map(|within| list(vec![name(&within.first), name(&within.last)], false))
}

/// A symmetry statement's call on one line, as [`print`] writes it, without
/// its `when`, which says only in which variants it exists: the name of its
/// correspondence (proposals/done/stick_blocks.md, "Naming").
pub(crate) fn symmetry_text(symmetry: &Symmetry) -> String {
    let mut p = symmetry_call(symmetry);
    if let P::Call { keywords, .. } = &mut p {
        keywords.retain(|(name, _)| *name != "when");
    }
    flat(&p)
}

fn symmetry(symmetry: &Symmetry) -> P {
    labelled(&symmetry.label, symmetry_call(symmetry))
}

fn symmetry_call(symmetry: &Symmetry) -> P {
    let (word, keywords) = match &symmetry.kind {
        SymmetryKind::MirrorX {
            nets,
            columns,
            within,
        } => (
            "mirror_x",
            Keywords::new()
                .p("nets", self::nets(nets))
                .p("columns", self::columns(columns))
                .p("within", self::within(within)),
        ),
        SymmetryKind::MirrorY {
            nets,
            columns,
            within,
            about,
            axis,
        } => (
            "mirror_y",
            Keywords::new()
                .p("nets", self::nets(nets))
                .p("columns", self::columns(columns))
                .p("within", self::within(within))
                .p("about", about.as_ref().map(name))
                .p("axis", axis.as_ref().map(name)),
        ),
        SymmetryKind::HalfTurn {
            nets,
            columns,
            within,
            about,
        } => (
            "half_turn",
            Keywords::new()
                .p("nets", self::nets(nets))
                .p("columns", self::columns(columns))
                .p("within", self::within(within))
                .p(
                    "about",
                    about.as_ref().map(|about| {
                        list(vec![contact_set(&about.a), contact_set(&about.b)], false)
                    }),
                ),
        ),
    };
    call(word, Vec::new(), keywords.entry(&symmetry.entry))
}

/// A reference of `kind` to what `name` names.
fn named(kind: Circuit, name: &Spanned<String>) -> P {
    P::Text(kind.written(&name.value))
}

fn f<T>(formula: &Formula<T>) -> P {
    P::Formula(formula.node.clone())
}

/// `written`'s text as [`print`] writes it, on one line.
pub(crate) fn statement_text(written: &Statement) -> String {
    flat(&statement(written))
}

/// The `layers` and the `when` of `written`, an ordered list, as [`print`]
/// writes them, each empty where it writes none.
pub(crate) fn conditions(written: &Statement) -> (String, String) {
    let layers = match &written.kind {
        StatementKind::LeftToRight { layers, .. } | StatementKind::TopToBottom { layers, .. } => {
            layers.as_ref().map(|layers| flat(&f(layers)))
        }
        _ => None,
    };
    let when = (written.entry.when.as_ref()).map(|when| flat(&P::Formula(when.node())));
    (layers.unwrap_or_default(), when.unwrap_or_default())
}

fn statement(statement: &Statement) -> P {
    let k = Keywords::new();
    let (word, args, keywords) = match &statement.kind {
        StatementKind::Spacing { a, b, times } => {
            ("spacing", vec![f(a), f(b)], k.required("times", times))
        }
        StatementKind::AllowMinSpace { nets, layers } => (
            "allow_min_space",
            Vec::new(),
            k.formula("nets", nets).formula("layers", layers),
        ),
        StatementKind::NoWidening { nets, layers } => (
            "no_widening",
            Vec::new(),
            k.formula("nets", nets).formula("layers", layers),
        ),
        StatementKind::NoEndPads { nets, layers, at } => (
            "no_end_pads",
            Vec::new(),
            k.formula("nets", nets).formula("layers", layers).entries(
                "at",
                at.iter().map(name).collect(),
                false,
            ),
        ),
        StatementKind::KeepClear { first, through } => (
            "keep_clear",
            vec![name(first)],
            k.p("through", through.as_ref().map(name)),
        ),
        StatementKind::SameMetal { devices, coverage } => (
            "same_metal",
            vec![f(devices)],
            k.required("coverage", coverage),
        ),
        StatementKind::Width {
            nets,
            value,
            layers,
        } => (
            "min_width",
            vec![f(nets), f(value)],
            k.formula("layers", layers),
        ),
        StatementKind::Shield { net, by } => ("shield", vec![f(net)], k.required("by", by)),
        StatementKind::AllowUnrelatedConductors { devices } => {
            ("allow_unrelated_conductors", vec![f(devices)], k)
        }
        StatementKind::Require { test } => ("require", vec![f(test)], k),
        StatementKind::SingleCuts { nets } => ("single_cuts", vec![f(nets)], k),
        StatementKind::LeftToRight { items, layers } => (
            "left_to_right",
            items.iter().map(name).collect(),
            k.formula("layers", layers),
        ),
        StatementKind::LeftToRightOfContacts {
            column,
            contacts,
            column_first,
        } => {
            let (column, contacts) = (name(column), contact_set(contacts));
            let args = if *column_first {
                vec![column, contacts]
            } else {
                vec![contacts, column]
            };
            ("left_to_right", args, k)
        }
        StatementKind::TopToBottom { items, layers } => (
            "top_to_bottom",
            items.iter().map(name).collect(),
            k.formula("layers", layers),
        ),
        StatementKind::LeastGap { a, b, length } => {
            ("least_gap", vec![name(a), name(b), f(length)], k)
        }
        StatementKind::MaxCentreDistance { a, b, length } => {
            ("max_centre_distance", vec![name(a), name(b), f(length)], k)
        }
        StatementKind::ExactGap { a, b, length } => {
            ("exact_gap", vec![name(a), name(b), f(length)], k)
        }
        StatementKind::Meet { a, b } => ("meet", vec![contact_set(a), contact_set(b)], k),
        StatementKind::LineUp { a, b } => ("line_up", vec![contact_set(a), contact_set(b)], k),
        StatementKind::ExcludeFill { rows } => ("exclude_fill", rows.iter().map(name).collect(), k),
        StatementKind::AlignLines { lines } => {
            ("align_lines", lines.iter().map(line_expr).collect(), k)
        }
        StatementKind::LineAt(spec) => return line_at_call(spec, &statement.entry),
    };
    call(word, args, keywords.entry(&statement.entry))
}
