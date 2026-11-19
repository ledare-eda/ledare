//! Printing: a [`Document`]'s canonical text (stick_format.md, "Formatting").
//!
//! The document becomes a tree of calls, lists, dicts and formulas, each of
//! which is printed on one line where it fits in [`WIDTH`] characters, and
//! else broken after its opening bracket, one element per line with a
//! trailing comma. `layout` and `frame` are always broken, and so are the
//! lists `frames`, `columns`, `rows`, `straps`, `symmetry` and `statements`.
//!
//! A string is written as JSON writes it, on one line however long; but a
//! `why`, prose, that doesn't fit on its line or holds a paragraph break is a
//! `"""` block wrapped at its words, where reading the block back gives the
//! string exactly, by the rule that benches and specs share
//! (ledare/file_format/prose).

use prose_blocks::{Lines, wrap_safe};

use crate::document::*;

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

/// The canonical text of `document`.
pub fn print(document: &Document) -> String {
    let mut lines = Vec::new();
    for binding in &document.formulas {
        let prefix = format!("{} = ", binding.name.value);
        lines.extend(fmt(
            &P::Formula(binding.value.clone()),
            "",
            &prefix,
            "",
            false,
        ));
    }
    if !document.formulas.is_empty() {
        lines.push(String::new());
    }
    lines.extend(fmt(&layout(&document.layout), "", "", "", true));
    let mut text = lines.join("\n");
    text.push('\n');
    text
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

/// `value` as a string literal: in double quotes, with `"`, `\` and the
/// control characters escaped, as Python's `json.dumps` writes it with
/// `ensure_ascii=False`.
pub(crate) fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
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
        P::Formula(node) => match &node.expr {
            Expr::List(values) => {
                let mut lines = vec![format!("{indent}{prefix}[")];
                for value in values {
                    lines.push(format!("{inner}{},", quote(&value.value)));
                }
                lines.push(format!("{indent}]{suffix}"));
                lines
            }
            Expr::Table { entries, key } => {
                let mut lines = vec![format!("{indent}{prefix}{{")];
                for (written, value) in entries {
                    let prefix = format!("{}: ", quote(&written.value));
                    lines.extend(fmt(&P::Formula(value.clone()), &inner, &prefix, ",", false));
                }
                lines.push(format!("{indent}}}[{}]{suffix}", formula(key, ANY)));
                lines
            }
            Expr::If { test, body, orelse } => vec![
                format!("{indent}{prefix}("),
                format!("{inner}{}", formula(body, OR)),
                format!("{inner}if {}", formula(test, OR)),
                format!("{inner}else {}", formula(orelse, ANY)),
                format!("{indent}){suffix}"),
            ],
            Expr::Logic { op, operands } => {
                let mut lines = vec![format!("{indent}{prefix}(")];
                for (index, operand) in operands.iter().enumerate() {
                    let text = formula(operand, NOT);
                    lines.push(if index == 0 {
                        format!("{inner}{text}")
                    } else {
                        format!("{inner}{} {text}", op.as_str())
                    });
                }
                lines.push(format!("{indent}){suffix}"));
                lines
            }
            _ => vec![one],
        },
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
        P::Formula(node) => formula(node, ANY),
        P::Text(text) => text.clone(),
        P::Prose(value) => quote(value),
    }
}

// The operators' precedences, lowest first, as Python's.
const ANY: u8 = 0;
const IF: u8 = 1;
const OR: u8 = 2;
const AND: u8 = 3;
const NOT: u8 = 4;
const COMPARE: u8 = 5;
const SUM: u8 = 6;
const TERM: u8 = 7;
const NEGATION: u8 = 8;
const ATOM: u8 = 9;

fn precedence(node: &Node) -> u8 {
    match &node.expr {
        Expr::If { .. } => IF,
        Expr::Logic {
            op: LogicOp::Or, ..
        } => OR,
        Expr::Logic {
            op: LogicOp::And, ..
        } => AND,
        Expr::Not(_) => NOT,
        Expr::Compare { .. } => COMPARE,
        Expr::Arith {
            op: ArithOp::Add | ArithOp::Sub,
            ..
        } => SUM,
        Expr::Arith { .. } => TERM,
        Expr::Neg(_) => NEGATION,
        _ => ATOM,
    }
}

/// `node` on one line, in parentheses if its precedence is below `least`.
/// An operand of `and` or `or` that is an `and`, an `or` or an `if` stands in
/// parentheses, whichever its precedence.
fn formula(node: &Node, least: u8) -> String {
    let text = match &node.expr {
        Expr::Bool(true) => "True".to_string(),
        Expr::Bool(false) => "False".to_string(),
        Expr::Int(value) => value.to_string(),
        Expr::Str(value) => quote(value),
        Expr::None => "None".to_string(),
        Expr::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(|value| quote(&value.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Name(name) => name.clone(),
        Expr::Parameter(path) => {
            let mut text = "p()".to_string();
            for field in path {
                text.push('.');
                text.push_str(&field.value);
            }
            text
        }
        Expr::Pdk => "pdk()".to_string(),
        Expr::If { test, body, orelse } => format!(
            "{} if {} else {}",
            formula(body, OR),
            formula(test, OR),
            formula(orelse, IF)
        ),
        Expr::Table { entries, key } => format!(
            "{{{}}}[{}]",
            entries
                .iter()
                .map(|(written, value)| format!(
                    "{}: {}",
                    quote(&written.value),
                    formula(value, ANY)
                ))
                .collect::<Vec<_>>()
                .join(", "),
            formula(key, ANY)
        ),
        Expr::Not(operand) => format!("not {}", formula(operand, NOT)),
        Expr::Neg(operand) => format!("-{}", formula(operand, NEGATION)),
        Expr::Arith { op, left, right } => {
            let level = precedence(node);
            format!(
                "{} {} {}",
                formula(left, level),
                op.as_str(),
                formula(right, level + 1)
            )
        }
        Expr::Compare { op, left, right } => format!(
            "{} {} {}",
            formula(left, SUM),
            op.as_str(),
            formula(right, SUM)
        ),
        Expr::Logic { op, operands } => operands
            .iter()
            .map(|operand| formula(operand, NOT))
            .collect::<Vec<_>>()
            .join(&format!(" {} ", op.as_str())),
    };
    if precedence(node) < least {
        format!("({text})")
    } else {
        text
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
            self.0.push(("when", P::Formula(when_node(when))));
        }
        self.0
    }

    fn done(self) -> Vec<(&'static str, P)> {
        self.0
    }
}

/// A `when` as the formula that it is written as.
fn when_node(when: &When) -> Node {
    let terms: Vec<Node> = when
        .terms
        .iter()
        .map(|term| {
            let name = Node {
                expr: Expr::Name(term.switch.value.clone()),
                range: term.switch.range,
            };
            if term.negated {
                Node {
                    expr: Expr::Not(Box::new(name)),
                    range: term.range,
                }
            } else {
                name
            }
        })
        .collect();
    match <[Node; 1]>::try_from(terms) {
        Ok([term]) => term,
        Err(terms) => Node {
            expr: Expr::Logic {
                op: LogicOp::And,
                operands: terms,
            },
            range: when.range,
        },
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

fn frame(frame: &Frame) -> P {
    let columns = frame
        .columns
        .iter()
        .map(|entry| match entry {
            ColumnsEntry::Column(column) => labelled(&column.label, self::column(&column.thing)),
            ColumnsEntry::LeftEnd(ends) => call(
                "left_end",
                ends.bands.iter().map(name).collect(),
                Vec::new(),
            ),
            ColumnsEntry::RightEnd(ends) => call(
                "right_end",
                ends.bands.iter().map(name).collect(),
                Vec::new(),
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
            .done(),
    )
}

fn pin<T, K>(pin: &Option<Pin<T, K>>) -> Option<P> {
    pin.as_ref().map(|pin| match pin {
        Pin::Formula(formula) => P::Formula(formula.node.clone()),
        Pin::Between { a, b, .. } => list(vec![name(a), name(b)], false),
    })
}

fn column(column: &Column) -> P {
    call(
        "column",
        vec![string(&column.net)],
        Keywords::new()
            .p("over", column.over.as_ref().map(contact_set))
            .formula("layer", &column.layer)
            .formula("to", &column.to)
            .p("pin", self::pin(&column.pin))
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
            .formula("turned", &row.turned)
            .entry(&row.entry),
    )
}

fn capacitors(row: &Capacitors) -> P {
    call(
        "capacitors",
        vec![P::Formula(row.pattern.node.clone())],
        Keywords::new()
            .required("contacts", &row.contacts)
            .formula("turned", &row.turned)
            .entry(&row.entry),
    )
}

fn via(via: &Labelled<Via>) -> P {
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

fn contacts<O>(contacts: &Contacts<O>, of: impl Fn(&O) -> P) -> P {
    parts(
        call(
            "contacts",
            vec![of(&contacts.of), string(&contacts.net)],
            Keywords::new().formula("cuts", &contacts.cuts).done(),
        ),
        &contacts.parts,
    )
}

fn gate(gate: &Gate) -> P {
    parts(
        call(
            "gate",
            vec![of(&gate.of), string(&gate.net)],
            Keywords::new().formula("cuts", &gate.cuts).done(),
        ),
        &gate.parts,
    )
}

fn contact_set(set: &ContactSet) -> P {
    parts(
        call(
            "contact_set",
            vec![contacts_of(&set.of), string(&set.net)],
            Vec::new(),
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
    let mut args = vec![string(&rail.net)];
    args.extend(rail.joins.iter().map(|join| match join {
        RailJoin::Column(column) => name(column),
        RailJoin::Via(via) => self::via(via),
        RailJoin::Contacts(set) => contacts(set, of),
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
            .p("pin", pin(&rail.pin))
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
    items
        .iter()
        .map(|item| match item {
            Item::One(join) => each(join),
            Item::Group(group) => list(group.joins.iter().map(&each).collect(), false),
        })
        .collect()
}

fn join(join: &Join) -> P {
    match join {
        Join::Column(column) => name(column),
        Join::Via(via) => self::via(via),
        Join::Contacts(set) => contacts(set, contacts_of),
        Join::Gate(gate) => self::gate(gate),
        Join::End(_) => call("end", Vec::new(), Vec::new()),
    }
}

fn wire(wire: &Wire) -> P {
    let mut args = vec![string(&wire.net)];
    args.extend(items(&wire.joins, join));
    call(
        "wire",
        args,
        Keywords::new()
            .formula("layer", &wire.layer)
            .formula("cuts", &wire.cuts)
            .formula("to", &wire.to)
            .p("pin", pin(&wire.pin))
            .entry(&wire.entry),
    )
}

fn strap(strap: &Strap) -> P {
    let mut args = vec![string(&strap.net)];
    args.extend(items(&strap.joins, |join| match join {
        StrapJoin::Name(thing) => name(thing),
        StrapJoin::Via(via) => self::via(via),
        StrapJoin::Contacts(set) => contacts(set, contacts_of),
        StrapJoin::Gate(gate) => self::gate(gate),
    }));
    call(
        "strap",
        args,
        Keywords::new()
            .formula("layer", &strap.layer)
            .formula("cuts", &strap.cuts)
            .entry(&strap.entry),
    )
}

fn nets(nets: &[(Spanned<String>, Spanned<String>)]) -> Option<P> {
    (!nets.is_empty()).then(|| {
        P::Dict(
            nets.iter()
                .map(|(a, b)| (quote(&a.value), string(b)))
                .collect(),
        )
    })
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
/// correspondence (proposals/stick_blocks.md, "Naming").
pub(crate) fn symmetry_text(symmetry: &Symmetry) -> String {
    let mut p = self::symmetry(symmetry);
    if let P::Call { keywords, .. } = &mut p {
        keywords.retain(|(name, _)| *name != "when");
    }
    flat(&p)
}

fn symmetry(symmetry: &Symmetry) -> P {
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
            within,
            about,
        } => (
            "mirror_y",
            Keywords::new()
                .p("nets", self::nets(nets))
                .p("within", self::within(within))
                .p("about", about.as_ref().map(name)),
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

fn f<T>(formula: &Formula<T>) -> P {
    P::Formula(formula.node.clone())
}

/// `written`'s text as [`print`] writes it, on one line.
pub(crate) fn statement_text(written: &Statement) -> String {
    flat(&statement(written))
}

fn statement(statement: &Statement) -> P {
    let k = Keywords::new();
    let (word, args, keywords) = match &statement.kind {
        StatementKind::Spacing { a, b, times } => {
            ("spacing", vec![f(a), f(b)], k.required("times", times))
        }
        StatementKind::LeastSpaces { nets, layers } => (
            "least_spaces",
            Vec::new(),
            k.formula("nets", nets).formula("layers", layers),
        ),
        StatementKind::Clear { first, last } => {
            let mut args = vec![name(first)];
            args.extend(last.as_ref().map(name));
            ("clear", args, k)
        }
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
            "width",
            vec![f(nets), f(value)],
            k.formula("layers", layers),
        ),
        StatementKind::Shield { net, by } => ("shield", vec![f(net)], k.required("by", by)),
        StatementKind::AllowUnrelatedConductors { devices } => {
            ("allow_unrelated_conductors", vec![f(devices)], k)
        }
        StatementKind::Abut { edges } => ("abut", edges.iter().map(f).collect(), k),
        StatementKind::PinsAt { pins } => ("pins_at", vec![f(pins)], k),
        StatementKind::Require { test } => ("require", vec![f(test)], k),
        StatementKind::SingleCuts { nets } => ("single_cuts", vec![f(nets)], k),
        StatementKind::LeftOf { a, b, layers } => (
            "left_of",
            vec![name(a), name(b)],
            k.formula("layers", layers),
        ),
        StatementKind::LeftOfContacts {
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
            ("left_of", args, k)
        }
        StatementKind::Above { a, b, layers } => {
            ("above", vec![name(a), name(b)], k.formula("layers", layers))
        }
        StatementKind::LeastGap { a, b, length } => {
            ("least_gap", vec![name(a), name(b), f(length)], k)
        }
        StatementKind::ExactGap { a, b, length } => {
            ("exact_gap", vec![name(a), name(b), f(length)], k)
        }
        StatementKind::CutChoices { mode } => ("cut_choices", vec![string(mode)], k),
    };
    call(word, args, keywords.entry(&statement.entry))
}
