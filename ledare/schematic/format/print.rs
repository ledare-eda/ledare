// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Printing: a [`Document`]'s canonical text (proposals/done/schematic_format.md,
//! "The front end", `schi_fmt`; proposals/done/schematic_geometry.md, "The formatter").
//!
//! The document becomes a tree of calls, lists, dicts and formulas, each of
//! which is printed on one line where it fits in [`WIDTH`] characters, and
//! else broken after its opening bracket, one element a line with a
//! trailing comma. `schematic(...)` is always broken, and so are its
//! `ports`, `parts`, `wires`, `labels`, `intents` and `requires`, the optional
//! ones left out where they are empty.
//!
//! The formulas come first, one a line, then a blank line, then
//! `schematic(...)`, its keywords in the order `ports`, `symbol`, `parts`,
//! `wires`, `labels`, `intents`, `requires`, `doc`; each word's keywords in
//! its signature's order, the vocabulary's table's, then geometry keywords
//! (`at`, `flip`, `turn`), then `when`, then `doc`, and a literal keyword
//! whose value is its default left out, as it says nothing.

use formulas::print::{Page, quote};
use reference_kinds::Kind;
use schematic_words::Keyword;

use crate::document::*;
use crate::paths::written;
use crate::prose;
use crate::words::{self, Literal};

/// The lines' width, in characters, that a call, list or dict is broken to
/// fit, and prose's block is wrapped to. No other string is broken, and a
/// line may be longer for it.
pub const WIDTH: usize = 100;

/// One level of indentation.
pub(crate) const INDENT: &str = "    ";

/// The page that a formula is broken on.
const PAGE: Page = Page {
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
    lines.extend(fmt(&schematic(&document.schematic), "", "", "", true));
    let mut text = lines.join("\n");
    text.push('\n');
    file_format::with_file_comment(&document.file_comment, text)
}

/// The canonical text of `entry`, one intent of a file's `intents`, as
/// [`print`] writes it in its list but from the first column and without
/// the comma after it: what an interactive view shows of a declaration as
/// its file states it (ledare/view/schematic).
pub fn print_intent(entry: &Intent) -> String {
    fmt(&intent(entry), "", "", "", false).join("\n")
}

/// Canonical single-line formula text for a device's sizing (used for
/// `ScenePart.size_formula`).
pub(crate) fn sizing_formula(sizing: &Sizing) -> String {
    match sizing {
        Sizing::Keywords(sizes) => sizes
            .iter()
            .map(|(size, node)| format!("{} = {}", size.keyword(), formulas::print::text(node)))
            .collect::<Vec<_>>()
            .join(", "),
        Sizing::Size { size, copies } => {
            let base = written(size, size.fields.len());
            match copies {
                Some(c) => format!("{base}, copies = {}", formulas::print::text(c)),
                None => base,
            }
        }
        Sizing::DummySwitch {
            switch,
            ratio: given,
            ..
        } => format!(
            "{}({}, {})",
            schematic_words::DUMMY_SWITCH_SIZE.word,
            written(switch, switch.fields.len()),
            flat(&ratio(given))
        ),
    }
}

/// What the printer lays out.
enum P {
    /// `word(args, keyword = value)`, broken even where it fits if `force`.
    Call {
        word: &'static str,
        args: Vec<P>,
        keywords: Vec<(&'static str, P)>,
        force: bool,
    },
    /// `[items]`, broken even where it fits if `force`.
    List { items: Vec<P>, force: bool },
    /// `{key: value}`, broken even where it fits if `force`.
    Dict {
        entries: Vec<(String, P)>,
        force: bool,
    },
    /// A formula.
    Formula(Node),
    /// A name or a literal, which is never broken.
    Text(String),
    /// Prose: `"..."`, or a `"""` block where it is wrap-safe and doesn't fit
    /// on its line or holds a paragraph break.
    Prose(String),
    /// SVG artwork: a `r"""..."""` block indented to its parent where lossless,
    /// else `"..."`.
    Art(String),
}

fn width(line: &str) -> usize {
    line.chars().count()
}

/// Whether `art` can be printed losslessly as an indented `r"""..."""` block
/// that `read::dedent_art` recovers byte-for-byte.
pub(crate) fn art_block_safe(art: &str) -> bool {
    if art.is_empty()
        || art.contains('\r')
        || art.contains("\"\"\"")
        || art.ends_with('"')
        || art.ends_with('\\')
    {
        return false;
    }
    let lines: Vec<&str> = art.split('\n').collect();
    let Some(first) = lines.first() else {
        return false;
    };
    let Some(last) = lines.last() else {
        return false;
    };
    if first.trim().is_empty() || last.trim().is_empty() {
        return false;
    }
    // Every empty line must be strictly empty (no spaces), and at least one
    // non-empty line must start at column 0 so dedenting recovers the exact
    // leading indentation of all lines.
    if lines.iter().any(|l| !l.is_empty() && l.trim().is_empty()) {
        return false;
    }
    lines
        .iter()
        .filter(|l| !l.is_empty())
        .any(|l| !l.starts_with([' ', '\t']))
}

/// Whether `p` holds multiline prose or artwork that no single line holds: so
/// `p` is broken, as is everything that holds it.
fn must_break(p: &P) -> bool {
    match p {
        P::Call { args, keywords, .. } => {
            args.iter().any(must_break) || keywords.iter().any(|(_, value)| must_break(value))
        }
        P::List { items, .. } => items.iter().any(must_break),
        P::Dict { entries, .. } => entries.iter().any(|(_, value)| must_break(value)),
        P::Prose(value) => prose::wrap_safe(value) && value.contains("\n\n"),
        P::Art(value) => art_block_safe(value),
        P::Formula(_) | P::Text(_) => false,
    }
}

/// `p`'s lines at `indent`, after `prefix` and before `suffix`.
fn fmt(p: &P, indent: &str, prefix: &str, suffix: &str, force: bool) -> Vec<String> {
    let force = force
        || matches!(
            p,
            P::Call { force: true, .. } | P::List { force: true, .. } | P::Dict { force: true, .. }
        )
        || must_break(p);
    let one = format!("{indent}{prefix}{}{suffix}", flat(p));
    if !force && width(&one) <= WIDTH {
        return vec![one];
    }
    let inner = format!("{indent}{INDENT}");
    match p {
        P::Call {
            word,
            args,
            keywords,
            ..
        } => {
            let mut lines = vec![format!("{indent}{prefix}{word}(")];
            for arg in args {
                lines.extend(fmt(arg, &inner, "", ",", false));
            }
            for (name, value) in keywords {
                lines.extend(fmt(value, &inner, &format!("{name} = "), ",", false));
            }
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
        P::Dict { entries, .. } => {
            let mut lines = vec![format!("{indent}{prefix}{{")];
            for (key, value) in entries {
                lines.extend(fmt(value, &inner, &format!("{key}: "), ",", false));
            }
            lines.push(format!("{indent}}}{suffix}"));
            lines
        }
        // A formula that doesn't fit on its line, which nothing forces.
        P::Formula(node) => formulas::print::lines(node, PAGE, indent, prefix, suffix),
        // Prose that doesn't fit on its line or holds a paragraph break,
        // where its block reads back as it.
        P::Prose(value) if prose::wrap_safe(value) => prose::block(value, indent, prefix, suffix),
        P::Art(value) if art_block_safe(value) => {
            let mut lines = vec![format!("{indent}{prefix}r\"\"\"")];
            for line in value.split('\n') {
                if line.is_empty() {
                    lines.push(String::new());
                } else {
                    lines.push(format!("{inner}{line}"));
                }
            }
            lines.push(format!("{indent}\"\"\"{suffix}"));
            lines
        }
        P::Text(_) | P::Prose(_) | P::Art(_) => vec![one],
    }
}

/// `p` on one line.
fn flat(p: &P) -> String {
    match p {
        P::Call {
            word,
            args,
            keywords,
            ..
        } => {
            let mut parts: Vec<String> = args.iter().map(flat).collect();
            parts.extend(
                keywords
                    .iter()
                    .map(|(name, value)| format!("{name} = {}", flat(value))),
            );
            format!("{word}({})", parts.join(", "))
        }
        P::List { items, .. } => format!(
            "[{}]",
            items.iter().map(flat).collect::<Vec<_>>().join(", ")
        ),
        P::Dict { entries, .. } => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| format!("{key}: {}", flat(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        P::Formula(node) => formulas::print::text(node),
        P::Text(text) => text.clone(),
        P::Prose(value) | P::Art(value) => quote(value),
    }
}

fn string(value: &Spanned<String>) -> P {
    P::Text(quote(&value.value))
}

fn point(pt: Point) -> P {
    P::Text(format!("({}, {})", pt.x, pt.y))
}

/// A reference of `kind`, `net("tail")`, which is never broken.
fn reference(kind: Kind, name: &str) -> P {
    P::Text(written_reference(kind, name))
}

fn written_reference(kind: Kind, name: &str) -> String {
    format!("{}({})", kind.word(), quote(name))
}

fn part_ref(name: &Spanned<String>) -> P {
    reference(Kind::Part, &name.value)
}

fn net_ref(name: &Spanned<String>) -> P {
    reference(Kind::Net, &name.value)
}

fn connection_ref(connection: &ConnectionRef) -> P {
    reference(
        connection.kind,
        &circuit_references::connection(&connection.part, &connection.name),
    )
}

/// A list of `items`, broken where it doesn't fit.
fn list_of(items: Vec<P>) -> P {
    P::List {
        items,
        force: false,
    }
}

fn parts_ref(names: &[Spanned<String>]) -> P {
    list_of(names.iter().map(part_ref).collect())
}

fn call(word: &'static str, args: Vec<P>, keywords: Vec<(&'static str, P)>) -> P {
    P::Call {
        word,
        args,
        keywords,
        force: false,
    }
}

/// `keywords`, and `doc` after them where there is one.
fn with_doc(
    mut keywords: Vec<(&'static str, P)>,
    doc: &Option<Spanned<String>>,
) -> Vec<(&'static str, P)> {
    if let Some(doc) = doc {
        keywords.push(("doc", P::Prose(doc.value.clone())));
    }
    keywords
}

/// `keywords`, then `when` and `doc` after them where there is each.
fn with_when_and_doc(
    mut keywords: Vec<(&'static str, P)>,
    when: &Option<When>,
    doc: &Option<Spanned<String>>,
) -> Vec<(&'static str, P)> {
    if let Some(when) = when {
        keywords.push(("when", P::Formula(when.node())));
    }
    with_doc(keywords, doc)
}

fn path(path: &Path) -> P {
    P::Text(written(path, path.fields.len()))
}

fn outline_slots(slots: &[OutlineSlot]) -> P {
    P::List {
        items: slots
            .iter()
            .map(|slot| match &slot.port {
                Some(name) => reference(Kind::OwnPort, name),
                None => P::Text("None".to_string()),
            })
            .collect(),
        force: false,
    }
}

fn block_symbol(symbol: &BlockSymbol) -> P {
    match symbol {
        BlockSymbol::Outline(outline) => {
            let mut keywords = Vec::new();
            if !outline.left.is_empty() {
                keywords.push(("left", outline_slots(&outline.left)));
            }
            if !outline.right.is_empty() {
                keywords.push(("right", outline_slots(&outline.right)));
            }
            if !outline.top.is_empty() {
                keywords.push(("top", outline_slots(&outline.top)));
            }
            if !outline.bottom.is_empty() {
                keywords.push(("bottom", outline_slots(&outline.bottom)));
            }
            if let Some(size) = &outline.size {
                keywords.push((
                    "size",
                    P::Text(format!("({}, {})", size.value.0, size.value.1)),
                ));
            }
            if !outline.names.is_empty() {
                keywords.push((
                    "names",
                    P::Dict {
                        entries: outline
                            .names
                            .iter()
                            .map(|(k, v)| (written_reference(Kind::OwnPort, &k.value), string(v)))
                            .collect(),
                        force: false,
                    },
                ));
            }
            if let Some(label) = &outline.label {
                keywords.push(("label", string(label)));
            }
            if let Some(art) = &outline.art {
                keywords.push(("art", P::Art(art.value.clone())));
            }
            P::Call {
                word: outline.kind.word(),
                args: Vec::new(),
                keywords,
                force: true,
            }
        }
        BlockSymbol::Drawn(drawn) => {
            let box_text = P::Text(format!(
                "(({}, {}), ({}, {}))",
                drawn.box_min.x, drawn.box_min.y, drawn.box_max.x, drawn.box_max.y
            ));
            let pins = P::Dict {
                entries: drawn
                    .pins
                    .iter()
                    .map(|pin| {
                        (
                            written_reference(Kind::OwnPort, &pin.name.value),
                            call(
                                "symbol_pin",
                                vec![point(pin.at), string(&pin.direction)],
                                Vec::new(),
                            ),
                        )
                    })
                    .collect(),
                force: true,
            };
            P::Call {
                word: "drawn",
                args: Vec::new(),
                keywords: vec![
                    ("box", box_text),
                    ("pins", pins),
                    ("art", P::Art(drawn.art.value.clone())),
                ],
                force: true,
            }
        }
    }
}

fn schematic(schematic: &Schematic) -> P {
    let mut keywords = vec![(
        "ports",
        P::List {
            items: schematic.ports.iter().map(port_entry).collect(),
            force: true,
        },
    )];
    if let Some(symbol) = &schematic.symbol {
        keywords.push(("symbol", block_symbol(symbol)));
    }
    keywords.push((
        "parts",
        P::Dict {
            entries: schematic
                .parts
                .iter()
                .map(|part| (quote(&part.name.value), self::part(part)))
                .collect(),
            force: true,
        },
    ));
    if !schematic.wires.is_empty() {
        keywords.push((
            "wires",
            P::List {
                items: schematic.wires.iter().map(wire).collect(),
                force: true,
            },
        ));
    }
    if !schematic.labels.is_empty() {
        keywords.push((
            "labels",
            P::List {
                items: schematic.labels.iter().map(label).collect(),
                force: true,
            },
        ));
    }
    if !schematic.intents.is_empty() {
        keywords.push((
            "intents",
            P::List {
                items: schematic.intents.iter().map(intent).collect(),
                force: true,
            },
        ));
    }
    if !schematic.requires.is_empty() {
        keywords.push((
            "requires",
            P::List {
                items: schematic.requires.iter().map(require).collect(),
                force: true,
            },
        ));
    }
    P::Call {
        word: "schematic",
        args: Vec::new(),
        keywords: with_doc(keywords, &schematic.doc),
        force: true,
    }
}

/// `value`, a port or `None`, as the model holds it and as it prints.
fn optional_port(value: &Option<Spanned<String>>) -> (Literal, P) {
    match value {
        Some(value) => (Literal::Other, reference(Kind::OwnPort, &value.value)),
        None => (Literal::Unset, P::Text("None".to_string())),
    }
}

/// `value`, a bool, as the model holds it and as it prints.
fn bool(value: bool) -> (Literal, P) {
    let text = if value { "True" } else { "False" };
    (Literal::Bool(value), P::Text(text.to_string()))
}

/// `value`, a list of `items`, as the model holds it and as it prints.
fn list(items: Vec<P>) -> (Literal, P) {
    (
        Literal::List {
            empty: items.is_empty(),
        },
        P::List {
            items,
            force: false,
        },
    )
}

/// `given`, each literal keyword of a word whose table's keywords are
/// `table` with its value, in the table's order, but those whose value is
/// their table's default, which says nothing.
fn literals(table: &[Keyword], given: Vec<(&'static str, (Literal, P))>) -> Vec<(&'static str, P)> {
    given
        .into_iter()
        .filter(|(name, (literal, _))| !words::says_nothing(table, name, *literal))
        .map(|(name, (_, value))| (name, value))
        .collect()
}

fn port_entry(entry: &PortEntry) -> P {
    match entry {
        PortEntry::Port(p) => port(p),
        PortEntry::Group(group) => port_group(group),
    }
}

fn port_group(group: &PortGroup) -> P {
    let members = P::List {
        items: group.ports.iter().map(port).collect(),
        force: false,
    };
    call(
        schematic_words::PORT_GROUP,
        vec![string(&group.name), members],
        with_doc(Vec::new(), &group.doc),
    )
}

fn port(port: &Port) -> P {
    let given = port
        .word
        .keywords()
        .iter()
        .map(|keyword| {
            let value = match keyword.name {
                "complement" => optional_port(&port.complement),
                "no_connect" => bool(port.no_connect),
                other => unreachable!("a port's word takes no `{other}`"),
            };
            (keyword.name, value)
        })
        .collect();
    let mut keywords = literals(port.word.keywords(), given);
    if let Some(at) = &port.at {
        let value = match at {
            PortAt::Point(pt) => point(*pt),
            PortAt::Connection(connection) => connection_ref(connection),
        };
        keywords.push(("at", value));
    }
    call(
        port.word.word,
        vec![string(&port.name)],
        with_doc(keywords, &port.doc),
    )
}

fn push_placement(keywords: &mut Vec<(&'static str, P)>, placement: &Placement) {
    keywords.push(("at", point(placement.at)));
    if placement.flip {
        keywords.push(("flip", P::Text("True".to_string())));
    }
    if placement.turn != 0 {
        keywords.push(("turn", P::Text(placement.turn.to_string())));
    }
}

fn part(part: &Part) -> P {
    match &part.kind {
        PartKind::Device(device) => {
            let mut keywords = match &device.sizing {
                Sizing::Keywords(sizes) => sizes
                    .iter()
                    .map(|(size, node)| (size.keyword(), P::Formula(node.clone())))
                    .collect(),
                Sizing::Size { size, copies } => {
                    let mut keywords = vec![("size", path(size))];
                    // A formula keyword, kept as written, `copies = 1` too.
                    if let Some(copies) = copies {
                        keywords.push(("copies", P::Formula(copies.clone())));
                    }
                    keywords
                }
                Sizing::DummySwitch {
                    switch,
                    ratio: given,
                    ..
                } => vec![(
                    "size",
                    call(
                        schematic_words::DUMMY_SWITCH_SIZE.word,
                        vec![path(switch), ratio(given)],
                        Vec::new(),
                    ),
                )],
            };
            push_placement(&mut keywords, &part.placement);
            call(
                device.word.word,
                vec![string(&device.class)],
                with_when_and_doc(keywords, &part.when, &part.doc),
            )
        }
        PartKind::Instance(instance) => {
            let mut keywords = Vec::new();
            push_placement(&mut keywords, &part.placement);
            call(
                "instance",
                vec![call("child", vec![string(&instance.child)], Vec::new())],
                with_when_and_doc(keywords, &part.when, &part.doc),
            )
        }
    }
}

fn wire_step(step: &WireStep) -> P {
    match step {
        WireStep::Connection(connection) => connection_ref(connection),
        WireStep::Port(name) => reference(Kind::OwnPort, &name.value),
        WireStep::Point(pt) => point(*pt),
        WireStep::X(val, _) => call("x", vec![P::Text(val.value.to_string())], Vec::new()),
        WireStep::Y(val, _) => call("y", vec![P::Text(val.value.to_string())], Vec::new()),
    }
}

fn wire(wire: &Wire) -> P {
    let steps = P::List {
        items: wire.steps.iter().map(wire_step).collect(),
        force: false,
    };
    call(
        "wire",
        vec![net_ref(&wire.net), steps],
        with_when_and_doc(Vec::new(), &wire.when, &wire.doc),
    )
}

fn label(label: &Label) -> P {
    let at = match &label.at {
        LabelAt::Connection(connection) => connection_ref(connection),
        LabelAt::Point(pt) => point(*pt),
    };
    let mut keywords = vec![("at", at)];
    if let Some(side) = &label.side {
        keywords.push(("side", P::Text(quote(side.value.as_str()))));
    }
    call(
        "label",
        vec![net_ref(&label.net)],
        with_when_and_doc(keywords, &label.when, &label.doc),
    )
}

/// A preset's `electrical` and `without`, each where it says something.
fn preset_keywords(electrical: &Option<Names>, without: &Names) -> Vec<(&'static str, P)> {
    let electrical = match electrical {
        Some(electrical) => list(electrical.iter().map(string).collect()),
        None => (Literal::Unset, P::Text("None".to_string())),
    };
    let without = list(without.iter().map(string).collect());
    literals(
        PresetWord::PreciseMatch.word().keywords,
        vec![("electrical", electrical), ("without", without)],
    )
}

fn ratio(ratio: &Ratio) -> P {
    match ratio {
        Ratio::Int(value) => P::Text(value.value.to_string()),
        Ratio::Pair {
            numerator,
            denominator,
            ..
        } => P::Text(format!("({numerator}, {denominator})")),
        Ratio::Path(at) => path(at),
    }
}

fn intent(intent: &Intent) -> P {
    let (word, args, keywords): (&'static str, Vec<P>, Vec<(&'static str, P)>) = match &intent.kind
    {
        IntentKind::Preset {
            word,
            members,
            electrical,
            without,
        } => (
            word.word().word,
            vec![parts_ref(members)],
            preset_keywords(electrical, without),
        ),
        IntentKind::PresetMatch {
            members,
            level,
            electrical,
            without,
        } => {
            let mut keywords = vec![("level", P::Formula(level.clone()))];
            keywords.extend(preset_keywords(electrical, without));
            ("preset_match", vec![parts_ref(members)], keywords)
        }
        IntentKind::Pair { word, a, b } => {
            (word.word().word, vec![part_ref(a), part_ref(b)], Vec::new())
        }
        IntentKind::ParasiticSymmetry {
            nets,
            capacitance,
            resistance,
            exclude_capacitances,
        } => {
            let excluded = exclude_capacitances
                .iter()
                .map(|(a, b)| {
                    let net = |name: &Spanned<String>| written_reference(Kind::Net, &name.value);
                    P::Text(format!("({}, {})", net(a), net(b)))
                })
                .collect();
            let keywords = literals(
                schematic_words::PARASITIC_SYMMETRY.keywords,
                vec![
                    ("nets", list(nets.iter().map(net_ref).collect())),
                    ("capacitance", bool(*capacitance)),
                    ("resistance", bool(*resistance)),
                    ("exclude_capacitances", list(excluded)),
                ],
            );
            (
                schematic_words::PARASITIC_SYMMETRY.word,
                Vec::new(),
                keywords,
            )
        }
        IntentKind::AgingCritical { device } => (
            schematic_words::AGING_CRITICAL.word,
            vec![part_ref(device)],
            Vec::new(),
        ),
        IntentKind::Net { word, net } => (word.word().word, vec![net_ref(net)], Vec::new()),
        IntentKind::ForwardBiased { junction, why } => (
            schematic_words::FORWARD_BIASED.word,
            vec![connection_ref(junction)],
            vec![("why", P::Prose(why.value.clone()))],
        ),
        IntentKind::DummySwitch {
            dummy,
            switch,
            node,
            ratio: given,
        } => (
            schematic_words::DUMMY_SWITCH.word,
            vec![part_ref(dummy)],
            vec![
                ("switch", part_ref(switch)),
                ("node", net_ref(node)),
                ("ratio", ratio(given)),
            ],
        ),
        IntentKind::Group { word, members } => (word.word, vec![parts_ref(members)], Vec::new()),
    };
    call(
        word,
        args,
        with_when_and_doc(keywords, &intent.when, &intent.doc),
    )
}

fn require(require: &Require) -> P {
    call(
        "require",
        vec![P::Formula(require.test.clone())],
        vec![("why", P::Prose(require.why.value.clone()))],
    )
}
