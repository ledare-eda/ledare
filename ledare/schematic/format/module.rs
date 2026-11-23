//! The module: the variant's drawing, its sheets that exist, parsed with
//! each part's pins, and the module's checks (proposals/done/schematic_format.md,
//! "The front end", its fourth and fifth steps), each failure at its place:
//! a part's at its entry, a port's and an intent's at its call, a drawn
//! element's at its name in the sheet that draws it, and a label's at the
//! label.
//!
//! The parse needs the variant, as an instance's pins are its child's
//! ports, and as its drawing is the sheets that exist in it, joined with
//! an empty line between two (`file_drawing::Sheets`). The checks are the
//! host's (ledare/schematic/procedural/checks.rs) in the words of a drawing:
//! every part that exists is drawn and every drawn element is a part that
//! exists, as a bench's fixture holds its elements; every pin is connected
//! and none alone on an unlabelled net; the nets' rule, with the nearest
//! net by name as a hint; and every part and net that an intent names is
//! the module's. They aren't the host's code, as a
//! drawn schematic's stand at places in the drawing. Where a part, a sheet
//! or an intent that is missing would exist but for its `when`, the
//! refusal says so.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use circuit_rust_proto::ledare::Port as CircuitPort;
use file_drawing::{At, Drawing as Drawn, Sheets};
use formulas::{Diagnostic, Span};
use schematic_parser::{Element, PinNames};

use crate::document::*;
use crate::variant::Present;

/// Each part's pins, each with its net, in the order of its kind's pins or
/// its child's ports, in the order of the parts that exist.
pub(crate) type Pins = Vec<Vec<(String, String)>>;

/// `when` as written, `dummies and not wide`.
pub(crate) fn written_when(when: &When) -> String {
    formulas::print::text(&when.node())
}

/// `items` as a reader reads a list of them: "`a`", "`a` and `b`", "`a`,
/// `b` and `c`".
pub(crate) fn listed<S: AsRef<str>>(items: &[S]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("`{}`", item.as_ref()))
        .collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The number of single-character edits that make `a` of `b`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// The module's net nearest `net`: the fewest single-character edits from
/// it, the first by name of those, where it is two edits or fewer, as the
/// host finds one.
fn nearest<'a>(net: &str, nets: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    nets.filter(|other| *other != net)
        .map(|other| (edits(net, other), other))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, other)| other)
}

/// The line, from 1, and the column, from 1 in characters, of the byte
/// `offset` of `text`.
pub(crate) fn line_and_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..offset].matches('\n').count() + 1;
    let column = text[line_start..offset].chars().count() + 1;
    (line as u32, column as u32)
}

/// `at` as a range of the file.
fn range(at: At) -> Span {
    Span::new(at.start, at.end)
}

/// The parts and the nets that `intent` names.
fn named(intent: &IntentKind) -> (Vec<&str>, Vec<&str>) {
    fn names(names: &Names) -> Vec<&str> {
        names.iter().map(|name| name.value.as_str()).collect()
    }
    match intent {
        IntentKind::Preset { members, .. }
        | IntentKind::PresetMatch { members, .. }
        | IntentKind::Group { members, .. } => (names(members), Vec::new()),
        IntentKind::Pair { a, b, .. } => (vec![&a.value, &b.value], Vec::new()),
        IntentKind::ParasiticSymmetry {
            nets,
            exclude_capacitances,
            ..
        } => (
            Vec::new(),
            names(nets)
                .into_iter()
                .chain(
                    exclude_capacitances
                        .iter()
                        .flat_map(|(a, b)| [a.value.as_str(), b.value.as_str()]),
                )
                .collect(),
        ),
        IntentKind::AgingCritical { device } | IntentKind::ForwardBiased { device, .. } => {
            (vec![&device.value], Vec::new())
        }
        IntentKind::Net { net, .. } => (Vec::new(), vec![&net.value]),
        IntentKind::DummySwitch {
            dummy,
            switch,
            node,
            ..
        } => (vec![&dummy.value, &switch.value], vec![&node.value]),
    }
}

/// The intent's word, as a refusal names it.
fn word(intent: &IntentKind) -> &'static str {
    match intent {
        IntentKind::Preset { word, .. } => word.word().word,
        IntentKind::PresetMatch { .. } => "preset_match",
        IntentKind::Pair { word, .. } => word.word().word,
        IntentKind::ParasiticSymmetry { .. } => schematic_words::PARASITIC_SYMMETRY.word,
        IntentKind::AgingCritical { .. } => schematic_words::AGING_CRITICAL.word,
        IntentKind::Net { word, .. } => word.word().word,
        IntentKind::ForwardBiased { .. } => schematic_words::FORWARD_BIASED.word,
        IntentKind::DummySwitch { .. } => schematic_words::DUMMY_SWITCH.word,
        IntentKind::Group { word, .. } => word.word,
    }
}

/// A pin on a net: its part's name and the pin, and where its part is drawn.
struct OnNet<'a> {
    part: &'a str,
    pin: &'a str,
    at: Option<At>,
}

impl OnNet<'_> {
    /// `b` of `C3`.
    fn named(&self) -> String {
        format!("`{}` of `{}`", self.pin, self.part)
    }
}

/// The pins `pins`, and the verb that agrees with them: "`b` of `R1` is",
/// "`b` of `R1` and `a` of `R2` are".
fn pins_are(pins: &[OnNet]) -> String {
    let named: Vec<String> = pins.iter().map(OnNet::named).collect();
    match named.split_last() {
        Some((last, [])) => format!("{last} is"),
        Some((last, rest)) => format!("{} and {last} are", rest.join(", ")),
        None => String::new(),
    }
}

/// Where the label `[net]` stands first in `drawn`, the variant's drawing.
fn label_at(drawn: &Sheets, net: &str) -> Option<At> {
    let label = format!("[{net}]");
    drawn
        .text()
        .split('\n')
        .enumerate()
        .find_map(|(index, line)| {
            let byte = line.find(&label)?;
            let column = line[..byte].chars().count() + 1;
            drawn.at(index + 1, column, label.chars().count())
        })
}

/// `sheet` where it stands in the file `text`, as `file_drawing` places a
/// drawing.
pub(crate) fn placed_sheet<'s>(text: &str, sheet: &'s Sheet) -> Drawn<'s> {
    let (line, column) = line_and_column(text, sheet.range.start as usize);
    Drawn {
        text: &sheet.text,
        place: Some(At {
            line,
            column,
            start: sheet.range.start,
            end: sheet.range.end,
        }),
    }
}

/// Why the part `part`, which exists, isn't in the variant's drawing: drawn
/// on a sheet of `drawing` that doesn't exist, whose `when` it names, or
/// drawn nowhere. Each sheet that doesn't exist is parsed alone, with
/// `pin_names`, for its elements.
fn undrawn(
    text: &str,
    drawing: &Drawing,
    present: &Present,
    pin_names: &PinNames,
    part: &Part,
) -> String {
    let name = &part.name.value;
    let absent = drawing.sheets.iter().filter(|sheet| {
        !present
            .sheets
            .iter()
            .any(|present| std::ptr::eq(*present, *sheet))
    });
    for sheet in absent {
        let drawn = placed_sheet(text, sheet).parse(pin_names);
        if let (Ok(drawn), Some(when)) = (drawn, &sheet.when)
            && drawn.elements.iter().any(|element| element.name == *name)
        {
            return format!(
                "`{name}` is drawn on a sheet that doesn't exist in this variant, as its `when`, \
                 `{}`, fails: draw it on a sheet that exists wherever the part does, or give the \
                 part that `when` too",
                written_when(when)
            );
        }
    }
    format!("`{name}` is not in the drawing: draw it, or leave it out of `parts`")
}

/// The drawing of `schematic`, a schematic of the file `text`, in a variant
/// whose entries that exist are `present`: its sheets that exist, parsed
/// with each part's pins, the ports of the child of each field of
/// `children` for an instance; and the module held to its checks. Each
/// part's pins and their nets, in the order of the parts that exist, or
/// every failure, in the order of the text.
pub(crate) fn draw(
    text: &str,
    schematic: &Schematic,
    present: &Present,
    children: &BTreeMap<String, Arc<Vec<CircuitPort>>>,
) -> Result<Pins, Vec<Diagnostic>> {
    let mut failures: Vec<Diagnostic> = Vec::new();
    let mut pin_names = PinNames::new();
    let exists = |part: &Part| present.parts.iter().any(|p| std::ptr::eq(*p, part));
    for part in &schematic.parts {
        let names = match &part.kind {
            PartKind::Device(device) => device.word.pins.iter().map(|p| p.to_string()).collect(),
            // A part that doesn't exist has its pins where its child is
            // named, so that a sheet that draws it parses.
            PartKind::Instance(instance) if !exists(part) => {
                match children.get(&instance.child.value) {
                    Some(ports) => ports.iter().map(|port| port.name.clone()).collect(),
                    None => continue,
                }
            }
            PartKind::Instance(instance) => match children.get(&instance.child.value) {
                Some(ports) => ports.iter().map(|port| port.name.clone()).collect(),
                None => {
                    let fields: Vec<&str> = children.keys().map(String::as_str).collect();
                    let named = if fields.is_empty() {
                        "it names no `children`".to_string()
                    } else {
                        format!("its `children` are {}", listed(&fields))
                    };
                    failures.push(Diagnostic::new(
                        instance.child.range,
                        format!(
                            "the block's BUILD names no child `{}`: {named}",
                            instance.child.value
                        ),
                    ));
                    continue;
                }
            },
        };
        pin_names.insert(part.name.value.clone(), names);
    }
    if !failures.is_empty() {
        return Err(failures);
    }
    let drawing = schematic
        .drawing
        .as_ref()
        .expect("module::draw is called on ASCII schematics with a `drawing`");
    let drawn = Sheets::new(
        present
            .sheets
            .iter()
            .map(|sheet| placed_sheet(text, sheet))
            .collect(),
    );
    let connectivity = match drawn.parse(&pin_names) {
        Ok(connectivity) => connectivity,
        Err(refusal) => {
            let at = refusal.at.map_or(drawing.range, range);
            return Err(vec![Diagnostic::new(at, refusal.message)]);
        }
    };
    let elements: BTreeMap<&str, &Element> = connectivity
        .elements
        .iter()
        .map(|element| (element.name.as_str(), element))
        .collect();
    let parts: BTreeSet<&str> = present
        .parts
        .iter()
        .map(|part| part.name.value.as_str())
        .collect();
    for part in &present.parts {
        if !elements.contains_key(part.name.value.as_str()) {
            failures.push(Diagnostic::new(
                part.range,
                undrawn(text, drawing, present, &pin_names, part),
            ));
        }
    }
    // The parts that don't exist in the variant, each with its `when`.
    let absent: BTreeMap<&str, &When> = schematic
        .parts
        .iter()
        .filter(|part| !parts.contains(part.name.value.as_str()))
        .filter_map(|part| Some((part.name.value.as_str(), part.when.as_ref()?)))
        .collect();
    let labelled: BTreeSet<&str> = connectivity
        .labeled_nets
        .iter()
        .map(String::as_str)
        .collect();
    let mut on_net: BTreeMap<&str, usize> = BTreeMap::new();
    for element in &connectivity.elements {
        for pin in &element.pins {
            if let Some(net) = &pin.net {
                *on_net.entry(net.as_str()).or_default() += 1;
            }
        }
    }
    for element in &connectivity.elements {
        let at = drawn.element(element).map_or(drawing.range, range);
        if let Some(when) = absent.get(element.name.as_str()) {
            failures.push(Diagnostic::new(
                at,
                format!(
                    "`{}` is drawn, and its part doesn't exist in this variant, as its `when`, \
                     `{}`, fails: draw it on a sheet of that `when`",
                    element.name,
                    written_when(when)
                ),
            ));
            continue;
        }
        if !parts.contains(element.name.as_str()) {
            failures.push(Diagnostic::new(
                at,
                format!(
                    "`{}` is drawn and is no part: give it its part in `parts`, as `\"{}\": \
                     nmos(\"core\", size = p().input)`",
                    element.name, element.name
                ),
            ));
            continue;
        }
        let unconnected: Vec<&str> = element
            .pins
            .iter()
            .filter(|pin| pin.net.is_none())
            .map(|pin| pin.name.as_str())
            .collect();
        if !unconnected.is_empty() {
            failures.push(Diagnostic::new(
                at,
                format!(
                    "{} of `{}` {}",
                    pin_list(&unconnected),
                    element.name,
                    if unconnected.len() == 1 {
                        "is not connected: draw its wire, or label it in a pin list"
                    } else {
                        "are not connected: draw their wires, or label them in a pin list"
                    }
                ),
            ));
        }
        let dangling: Vec<&str> = element
            .pins
            .iter()
            .filter(|pin| {
                pin.net
                    .as_deref()
                    .is_some_and(|net| !labelled.contains(net) && on_net[net] == 1)
            })
            .map(|pin| pin.name.as_str())
            .collect();
        if !dangling.is_empty() {
            failures.push(Diagnostic::new(
                at,
                format!(
                    "{} of `{}` {}",
                    pin_list(&dangling),
                    element.name,
                    if dangling.len() == 1 {
                        "is connected to nothing else: draw its wire to a net"
                    } else {
                        "are connected to nothing else: draw their wires to nets"
                    }
                ),
            ));
        }
    }
    if !failures.is_empty() {
        failures.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        return Err(failures);
    }
    // Every part that exists is drawn, with every pin on a net, from here.
    let pins: Pins = present
        .parts
        .iter()
        .map(|part| {
            elements[part.name.value.as_str()]
                .pins
                .iter()
                .map(|pin| (pin.name.clone(), pin.net.clone().unwrap_or_default()))
                .collect()
        })
        .collect();
    let parsed = Parsed {
        sheets: &drawn,
        labelled: &labelled,
        elements: &elements,
    };
    failures.extend(nets(schematic, drawing, present, &parsed, &pins, &absent));
    failures.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
    if failures.is_empty() {
        Ok(pins)
    } else {
        Err(failures)
    }
}

/// `pins` as a refusal names a part's: "pin `d`", "pins `d` and `s`".
fn pin_list(pins: &[&str]) -> String {
    match pins {
        [one] => format!("pin `{one}`"),
        _ => format!("pins {}", listed(pins)),
    }
}

/// The variant's drawing, parsed: its sheets, its labelled nets and its
/// elements by name.
struct Parsed<'a> {
    sheets: &'a Sheets<'a>,
    labelled: &'a BTreeSet<&'a str>,
    elements: &'a BTreeMap<&'a str, &'a Element>,
}

/// The failures of the nets' rule and of the names that the intents that
/// exist give, of the variant's drawing, `drawn`, whose every part that
/// exists, of `present`, is drawn with every pin on a net, `pins`. A part
/// that an intent names and that doesn't exist in the variant is one of
/// `absent`, with its `when`.
fn nets(
    schematic: &Schematic,
    drawing: &Drawing,
    present: &Present,
    drawn: &Parsed,
    pins: &Pins,
    absent: &BTreeMap<&str, &When>,
) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    let ports: BTreeSet<&str> = schematic
        .ports
        .iter()
        .map(|port| port.name.value.as_str())
        .collect();
    // Each net with the pins on it, its parts in the order of their names,
    // as the declarations hold them.
    let mut order: Vec<usize> = (0..present.parts.len()).collect();
    order.sort_by(|a, b| {
        present.parts[*a]
            .name
            .value
            .cmp(&present.parts[*b].name.value)
    });
    let mut on: BTreeMap<&str, Vec<OnNet>> = BTreeMap::new();
    for index in order {
        let part = present.parts[index];
        let at = drawn
            .sheets
            .element(drawn.elements[part.name.value.as_str()]);
        for (pin, net) in &pins[index] {
            on.entry(net.as_str()).or_default().push(OnNet {
                part: &part.name.value,
                pin,
                at,
            });
        }
    }
    let connected: BTreeSet<&str> = on.keys().copied().chain(ports.iter().copied()).collect();
    let near = |net: &str| match nearest(net, connected.iter().copied()) {
        Some(near) => format!("; the nearest of the module's nets is `{near}`"),
        None => String::new(),
    };
    for (net, pins) in &on {
        if !ports.contains(net) && pins.len() == 1 {
            let at = pins[0].at.map_or(drawing.range, range);
            failures.push(Diagnostic::new(
                at,
                format!(
                    "the net `{net}` is on one pin, {}, and a net that is no port is on two pins \
                     at least{}",
                    pins[0].named(),
                    near(net)
                ),
            ));
        }
    }
    for label in drawn.labelled {
        if !ports.contains(label) && !on.contains_key(label) {
            let at = label_at(drawn.sheets, label).map_or(drawing.range, range);
            failures.push(Diagnostic::new(
                at,
                format!(
                    "the net `{label}` is labelled on no pin, and a net that is no port is on two \
                     pins at least{}",
                    near(label)
                ),
            ));
        }
    }
    for port in &schematic.ports {
        let name = port.name.value.as_str();
        let pins = on.get(name).map_or(&[][..], Vec::as_slice);
        if port.no_connect && !pins.is_empty() {
            failures.push(Diagnostic::new(
                port.range,
                format!(
                    "the port `{name}` is `no_connect = True`, but {} on it",
                    pins_are(pins)
                ),
            ));
        } else if !port.no_connect && pins.is_empty() {
            failures.push(Diagnostic::new(
                port.range,
                format!(
                    "the port `{name}` is on no pin: a port that nothing in the module connects \
                     is `no_connect = True`"
                ),
            ));
        }
    }
    failures.extend(check_intents(schematic, present, pins, absent));
    failures
}

/// Checks that every part and net named by a present intent belongs to the
/// module, with a `when` hint when a named part is absent in this variant.
pub(crate) fn check_intents(
    schematic: &Schematic,
    present: &Present,
    pins: &Pins,
    absent: &BTreeMap<&str, &When>,
) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    let ports: BTreeSet<&str> = schematic
        .ports
        .iter()
        .map(|port| port.name.value.as_str())
        .collect();
    let connected: BTreeSet<&str> = pins
        .iter()
        .flat_map(|part_pins| part_pins.iter().map(|(_, net)| net.as_str()))
        .chain(ports)
        .collect();
    let parts: BTreeSet<&str> = present
        .parts
        .iter()
        .map(|part| part.name.value.as_str())
        .collect();
    for intent in &present.intents {
        let word = word(&intent.kind);
        let (named_parts, named_nets) = named(&intent.kind);
        for name in named_parts {
            if let Some(when) = absent.get(name) {
                failures.push(Diagnostic::new(
                    intent.range,
                    format!(
                        "`{word}` names `{name}`, which doesn't exist in this variant, as its \
                         `when`, `{}`, fails: give the intent that `when` too",
                        written_when(when)
                    ),
                ));
            } else if !parts.contains(name) {
                failures.push(Diagnostic::new(
                    intent.range,
                    format!("`{word}` names `{name}`, which is no part of the module"),
                ));
            }
        }
        for name in named_nets {
            if !connected.contains(name) {
                failures.push(Diagnostic::new(
                    intent.range,
                    format!("`{word}` names `{name}`, which is no net of the module"),
                ));
            }
        }
    }
    failures
}
