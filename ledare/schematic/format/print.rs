//! Printing: a [`Document`]'s canonical text (proposals/done/schematic_format.md,
//! "The front end", `schi_fmt`).
//!
//! The document becomes a tree of calls, lists, dicts and formulas, each of
//! which is printed on one line where it fits in [`WIDTH`] characters, and
//! else broken after its opening bracket, one element a line with a
//! trailing comma. `schematic(...)` is always broken, and so are its
//! `ports`, `parts`, `intents` and `requires`, the last two left out where
//! they are empty.
//!
//! The formulas come first, one a line, then a blank line, then
//! `schematic(...)`, its keywords in the order `ports`, `drawing`, `parts`,
//! `intents`, `requires`, `doc`; each word's keywords in its signature's
//! order, the vocabulary's table's, then `when`, then `doc`, and a literal
//! keyword whose value is its table's default left out, as it says nothing.
//! `parts` and `intents` keep the author's order. A formula is printed as
//! the crate `formulas` prints it, a table's keys in alphabetical order, and
//! a `when` as the formula that it is written as; a string as JSON writes
//! it, on one line however long; the drawing as it is, raw
//! (`file_drawing::print`), one string where it is one sheet with neither a
//! `when` nor a doc, and else a list of sheets, each `sheet(...)` always
//! broken, as a drawing holds lines; and prose as a `"""` block wrapped at
//! its words where it doesn't fit on its line or holds a paragraph break,
//! and where the block reads back as the string exactly (prose.rs).

use formulas::print::{Page, quote};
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
    text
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
    /// `{key: value}`, always broken.
    Dict(Vec<(String, P)>),
    /// A formula.
    Formula(Node),
    /// A name, a literal or the drawing, which is never broken.
    Text(String),
    /// Prose: `"..."`, or a `"""` block where it is wrap-safe and doesn't fit
    /// on its line or holds a paragraph break.
    Prose(String),
}

fn width(line: &str) -> usize {
    line.chars().count()
}

/// Whether `p` holds prose whose block is of paragraphs, which no line
/// holds: so `p` is broken, as is everything that holds it.
fn paragraphs(p: &P) -> bool {
    match p {
        P::Call { args, keywords, .. } => {
            args.iter().any(paragraphs) || keywords.iter().any(|(_, value)| paragraphs(value))
        }
        P::List { items, .. } => items.iter().any(paragraphs),
        P::Dict(entries) => entries.iter().any(|(_, value)| paragraphs(value)),
        P::Prose(value) => prose::wrap_safe(value) && value.contains("\n\n"),
        P::Formula(_) | P::Text(_) => false,
    }
}

/// `p`'s lines at `indent`, after `prefix` and before `suffix`.
fn fmt(p: &P, indent: &str, prefix: &str, suffix: &str, force: bool) -> Vec<String> {
    let force = force
        || matches!(
            p,
            P::Call { force: true, .. } | P::List { force: true, .. } | P::Dict(_)
        )
        || paragraphs(p);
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
        // Prose that doesn't fit on its line or holds a paragraph break,
        // where its block reads back as it.
        P::Prose(value) if prose::wrap_safe(value) => prose::block(value, indent, prefix, suffix),
        P::Text(_) | P::Prose(_) => vec![one],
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

fn string(value: &Spanned<String>) -> P {
    P::Text(quote(&value.value))
}

fn names(names: &[Spanned<String>]) -> P {
    P::List {
        items: names.iter().map(string).collect(),
        force: false,
    }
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

/// The drawing: its one sheet's string, where that sheet has neither a
/// `when` nor a doc, and else its sheets.
fn drawing(drawing: &Drawing) -> P {
    match drawing.sheets.as_slice() {
        [
            Sheet {
                text,
                when: None,
                doc: None,
                ..
            },
        ] => P::Text(file_drawing::print(text)),
        sheets => P::List {
            items: sheets
                .iter()
                .map(|sheet| P::Call {
                    word: "sheet",
                    args: vec![P::Text(file_drawing::print(&sheet.text))],
                    keywords: with_when_and_doc(Vec::new(), &sheet.when, &sheet.doc),
                    force: true,
                })
                .collect(),
            force: true,
        },
    }
}

fn path(path: &Path) -> P {
    P::Text(written(path, path.fields.len()))
}

fn schematic(schematic: &Schematic) -> P {
    let mut keywords = vec![
        (
            "ports",
            P::List {
                items: schematic.ports.iter().map(port).collect(),
                force: true,
            },
        ),
        ("drawing", drawing(&schematic.drawing)),
        (
            "parts",
            P::Dict(
                schematic
                    .parts
                    .iter()
                    .map(|part| (quote(&part.name.value), self::part(part)))
                    .collect(),
            ),
        ),
    ];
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

/// `value`, a string or `None`, as the model holds it and as it prints.
fn optional(value: &Option<Spanned<String>>) -> (Literal, P) {
    match value {
        Some(value) => (Literal::Other, string(value)),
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

fn port(port: &Port) -> P {
    let given = port
        .word
        .keywords()
        .iter()
        .map(|keyword| {
            let value = match keyword.name {
                "edge" => optional(&port.edge),
                "complement" => optional(&port.complement),
                "no_connect" => bool(port.no_connect),
                other => unreachable!("a port's word takes no `{other}`"),
            };
            (keyword.name, value)
        })
        .collect();
    let keywords = literals(port.word.keywords(), given);
    call(
        port.word.word,
        vec![string(&port.name)],
        with_doc(keywords, &port.doc),
    )
}

fn part(part: &Part) -> P {
    match &part.kind {
        PartKind::Device(device) => {
            let keywords = match &device.sizing {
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
            call(
                device.word.word,
                vec![string(&device.class)],
                with_when_and_doc(keywords, &part.when, &part.doc),
            )
        }
        PartKind::Instance(instance) => call(
            "instance",
            vec![call("child", vec![string(&instance.child)], Vec::new())],
            with_when_and_doc(Vec::new(), &part.when, &part.doc),
        ),
    }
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
            vec![names(members)],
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
            ("preset_match", vec![names(members)], keywords)
        }
        IntentKind::Pair { word, a, b } => {
            (word.word().word, vec![string(a), string(b)], Vec::new())
        }
        IntentKind::ParasiticSymmetry {
            nets,
            capacitance,
            resistance,
            exclude_capacitances,
        } => {
            let excluded = exclude_capacitances
                .iter()
                .map(|(a, b)| P::Text(format!("({}, {})", quote(&a.value), quote(&b.value))))
                .collect();
            let keywords = literals(
                schematic_words::PARASITIC_SYMMETRY.keywords,
                vec![
                    ("nets", list(nets.iter().map(string).collect())),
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
            vec![string(device)],
            Vec::new(),
        ),
        IntentKind::Net { word, net } => (word.word().word, vec![string(net)], Vec::new()),
        IntentKind::ForwardBiased {
            device,
            terminal,
            why,
        } => (
            schematic_words::FORWARD_BIASED.word,
            vec![string(device), string(terminal)],
            vec![("why", P::Prose(why.value.clone()))],
        ),
        IntentKind::DummySwitch {
            dummy,
            switch,
            node,
            ratio: given,
        } => (
            schematic_words::DUMMY_SWITCH.word,
            vec![string(dummy)],
            vec![
                ("switch", string(switch)),
                ("node", string(node)),
                ("ratio", ratio(given)),
            ],
        ),
        IntentKind::Group { word, members } => (word.word, vec![names(members)], Vec::new()),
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
