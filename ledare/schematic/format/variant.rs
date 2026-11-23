//! A file in one variant of its block (proposals/done/schematic_format.md,
//! "The front end", its third step): first its `require`s held, with the
//! formulas that they read; then, where every one holds, its switches, so
//! which of its parts, wires, labels, intents and sheets exist there by their
//! `when`s, its formulas evaluated on the variant's parameters, every one bound
//! at its top and each of an entry that exists, and each path of an entry that
//! exists read, a file reading the fields that it names and no other ("What
//! a file reads"). A formula of an entry that doesn't exist in the variant
//! isn't evaluated there, so a path through a message that is unset there
//! is never read.
//!
//! A variant that fails a `require` stops there, its failures every
//! `require` that fails and each error of a formula that one reads: the
//! parameters are none that the schematic is for, so the errors of what the
//! `require`s guard, a `//` by zero or a `copies` of 0, would only repeat
//! them (docs/schematic_format.md, "`require`").
//!
//! The formulas are the crate `formulas`' (`Evaluator::without_pdk`), whose
//! words a formula's failure keeps, and so are the switches
//! (`formulas::Switches`). A size by its path reads each of its four fields
//! as a formula reads `p().input.w`, so that a length that holds no whole
//! number of nm fails in the formulas' words; a ratio by its path is read
//! as `units.fraction` reads it, which refuses a denominator that isn't
//! positive.

use std::collections::BTreeSet;

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value as Field};
use formulas::{Diagnostic, Evaluated, Evaluator, Expr, Switches, Value};
use schematic_words::{MosfetSize, PresetWord, Size, Sizes};

use crate::document::*;
use crate::paths::written;
use crate::schema::Schema;

/// The entries of a schematic that exist in a variant, by their `when`s:
/// its parts, wires, labels, intents and ASCII sheets, each in the file's
/// order. Its ports always do.
pub(crate) struct Present<'d> {
    /// The parts that exist.
    pub parts: Vec<&'d Part>,
    /// The wires that exist (geometry form).
    pub wires: Vec<&'d Wire>,
    /// The labels that exist (geometry form).
    pub labels: Vec<&'d Label>,
    /// The intents that exist.
    pub intents: Vec<&'d Intent>,
    /// The sheets that exist, whose drawing is the variant's (ASCII form).
    pub sheets: Vec<&'d Sheet>,
}

/// A file in a variant: the entries that exist there, and what they take of
/// it.
pub(crate) struct InVariant<'d> {
    /// The entries that exist; none where a `require` fails, as the
    /// variant stops there, or where a switch that any `when` names fails,
    /// even one that another switch of its `when` makes false, as what the
    /// drawing would be is then unknown, which the variant's failures say
    /// why.
    pub present: Option<Present<'d>>,
    /// What the entries that exist take of the variant, or every failure of
    /// its formulas, its `require`s and its paths.
    pub variant: Result<Variant, Vec<Diagnostic>>,
}

/// What a variant gives each entry that exists: each part's sizes, and each
/// intent's ratio or preset where it has one.
pub(crate) struct Variant {
    /// Each part's sizes, in the order of the parts that exist; none for an
    /// instance.
    pub sizes: Vec<Option<Sizes>>,
    /// What each intent took of the variant, in the order of the intents
    /// that exist.
    pub intents: Vec<Chosen>,
}

/// What an intent took of the variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chosen {
    /// Nothing: its arguments are literals.
    Nothing,
    /// A dummy switch's ratio, as written or read by its path.
    Ratio(schematic_words::Ratio),
    /// The preset that a `preset_match`'s level chose.
    Preset(PresetWord),
}

/// The preset of each level that names one, by its name in lower case.
const PRESETS: [(&str, PresetWord); 3] = [
    ("minimal", PresetWord::MinimalMatch),
    ("moderate", PresetWord::ModerateMatch),
    ("precise", PresetWord::PreciseMatch),
];

/// The entries of `entries` that exist, each beside whether it does.
fn existing<'d, T>(entries: &[(&'d T, Option<bool>)]) -> Vec<&'d T> {
    entries
        .iter()
        .filter(|(_, exists)| *exists == Some(true))
        .map(|(entry, _)| *entry)
        .collect()
}

/// Each switch that a `when` of `schematic` names, by name.
fn switch_names(schematic: &Schematic) -> BTreeSet<String> {
    let sheet_whens = schematic
        .drawing
        .iter()
        .flat_map(|drawing| drawing.sheets.iter().map(|sheet| &sheet.when));
    let whens = schematic
        .parts
        .iter()
        .map(|part| &part.when)
        .chain(schematic.wires.iter().map(|wire| &wire.when))
        .chain(schematic.labels.iter().map(|label| &label.when))
        .chain(schematic.intents.iter().map(|intent| &intent.when))
        .chain(sheet_whens);
    whens
        .flatten()
        .flat_map(|when| when.terms.iter().map(|term| term.switch.value.clone()))
        .collect()
}

/// `document` in the variant of `parameters`, a message of `schema`'s
/// parameters: the entries that exist there, and what each takes of it, or
/// its failures, each at its place, in the order of the text: every
/// `require` that fails, and each error of a formula that one reads, where
/// any fails; else every failure of its formulas and its paths.
pub(crate) fn evaluate<'d>(
    document: &'d Document,
    schema: &Schema,
    parameters: &DynamicMessage,
) -> InVariant<'d> {
    let schematic = &document.schematic;
    let evaluator = || {
        Evaluator::without_pdk(&document.formulas, schema.formulas(), parameters)
            .expect("the parameters are a message of the schema's parameters")
    };
    // The `require`s first, in an evaluator of their own, so that it holds
    // the failures of the formulas that they read and no other's. The
    // evaluator that follows evaluates those formulas again, a few
    // operations, rather than the crate keeping what one evaluator has.
    let mut requires = evaluator();
    for require in &schematic.requires {
        requires.require(&require.test, Some(&require.why));
    }
    if let Err(failures) = requires.finish() {
        return InVariant {
            present: None,
            variant: Err(failures),
        };
    }
    let mut evaluator = evaluator();
    for binding in &document.formulas {
        evaluator.named(&binding.name.value);
    }
    // A switch that fails is unknown; its failure is the evaluator's. An
    // entry whose `when` another of its switches decides, `off` of
    // `broken and off`, is known not to exist, and its formulas aren't
    // evaluated; but the variant's drawing is checked only where every
    // switch is known, as what a failed switch would have chosen is not.
    let switches = Switches::evaluate(&mut evaluator, switch_names(schematic));
    let exists = |when: &Option<When>| switches.exists(when.as_ref());
    let parts: Vec<(&Part, Option<bool>)> = schematic
        .parts
        .iter()
        .map(|part| (part, exists(&part.when)))
        .collect();
    let wires: Vec<(&Wire, Option<bool>)> = schematic
        .wires
        .iter()
        .map(|wire| (wire, exists(&wire.when)))
        .collect();
    let labels: Vec<(&Label, Option<bool>)> = schematic
        .labels
        .iter()
        .map(|label| (label, exists(&label.when)))
        .collect();
    let intents: Vec<(&Intent, Option<bool>)> = schematic
        .intents
        .iter()
        .map(|intent| (intent, exists(&intent.when)))
        .collect();
    let sheets: Vec<(&Sheet, Option<bool>)> = schematic
        .drawing
        .iter()
        .flat_map(|drawing| drawing.sheets.iter())
        .map(|sheet| (sheet, exists(&sheet.when)))
        .collect();
    let known = switches.iter().all(|(_, value)| value.is_some());
    let present = Present {
        parts: existing(&parts),
        wires: existing(&wires),
        labels: existing(&labels),
        intents: existing(&intents),
        sheets: existing(&sheets),
    };
    let mut failures = Vec::new();
    let sizes = present
        .parts
        .iter()
        .map(|part| match &part.kind {
            PartKind::Device(device) => {
                sizes(&mut evaluator, parameters, &device.sizing, &mut failures)
            }
            PartKind::Instance(_) => None,
        })
        .collect();
    let mut chosen_intents = Vec::new();
    for intent in &present.intents {
        let chosen = match &intent.kind {
            IntentKind::DummySwitch { ratio, .. } => match self::ratio(parameters, ratio) {
                Ok(ratio) => Chosen::Ratio(ratio),
                Err(failure) => {
                    failures.push(failure);
                    Chosen::Nothing
                }
            },
            IntentKind::PresetMatch { level, .. } => match evaluator.position(level) {
                Some(Evaluated {
                    value: Value::Str(name),
                    ..
                }) => match PRESETS.iter().find(|(preset, _)| *preset == name) {
                    Some((_, preset)) => Chosen::Preset(*preset),
                    None => {
                        let named: Vec<String> = PRESETS
                            .iter()
                            .map(|(preset, _)| format!("\"{preset}\""))
                            .collect();
                        failures.push(Diagnostic::new(
                            level.range,
                            format!(
                                "`preset_match`'s level is \"{name}\", which names no preset: a \
                                 level is {}, {} or {}",
                                named[0], named[1], named[2]
                            ),
                        ));
                        Chosen::Nothing
                    }
                },
                // A failure of the formula is the evaluator's diagnostic; the
                // typing holds its value to a string.
                _ => Chosen::Nothing,
            },
            _ => Chosen::Nothing,
        };
        chosen_intents.push(chosen);
    }
    if let Err(diagnostics) = evaluator.finish() {
        failures.extend(diagnostics);
    }
    let variant = if failures.is_empty() {
        Ok(Variant {
            sizes,
            intents: chosen_intents,
        })
    } else {
        failures.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        Err(failures)
    };
    InVariant {
        present: known.then_some(present),
        variant,
    }
}

/// A device's sizes in the variant, as its call gives them, each that it
/// leaves out none, and a resistor's width `None` none too, for its
/// class's own; or none after the diagnostic of why it has none: the
/// evaluator's of a formula that fails, or `failures`' of what the
/// vocabulary refuses, `copies` and `dummy_switch_size` each at its place.
fn sizes(
    evaluator: &mut Evaluator,
    parameters: &DynamicMessage,
    sizing: &Sizing,
    failures: &mut Vec<Diagnostic>,
) -> Option<Sizes> {
    match sizing {
        Sizing::Keywords(given) => {
            let mut sizes = Sizes::default();
            let mut ok = true;
            for (size, node) in given {
                match evaluator.position(node).map(|evaluated| evaluated.value) {
                    Some(Value::Int(value)) => sizes.set(*size, value),
                    // A resistor's `w = None`, its class's own, which typing
                    // allows of a resistor's width alone.
                    Some(Value::None) => {}
                    Some(_) | None => ok = false,
                }
            }
            ok.then_some(sizes)
        }
        Sizing::Size { size, copies } => {
            let read = mosfet_size(evaluator, size);
            let copies = match copies {
                None => Some(None),
                Some(node) => match evaluator.position(node).map(|evaluated| evaluated.value) {
                    Some(Value::Int(copies)) => Some(Some((copies, node.range))),
                    _ => None,
                },
            };
            let (read, copies) = (read?, copies?);
            let Some((copies, at)) = copies else {
                return Some(read.sizes());
            };
            match read.copies(copies) {
                Ok(copied) => Some(copied.sizes()),
                Err(refused) => {
                    failures.push(Diagnostic::new(at, refused.to_string()));
                    None
                }
            }
        }
        Sizing::DummySwitch {
            switch,
            ratio: given,
            range,
        } => {
            let read = mosfet_size(evaluator, switch);
            let given = match ratio(parameters, given) {
                Ok(given) => Some(given),
                Err(failure) => {
                    failures.push(failure);
                    None
                }
            };
            let (read, given) = (read?, given?);
            match schematic_words::dummy_switch_size(read, given) {
                Ok(dummy) => Some(dummy.sizes()),
                Err(refused) => {
                    failures.push(Diagnostic::new(*range, refused.to_string()));
                    None
                }
            }
        }
    }
}

/// The `ledare.MosfetSize` at `path`, each of its four fields read as a
/// formula reads it, `p().input.w`, where the path stands; or none after
/// the evaluator's diagnostic of a field that fails.
fn mosfet_size(evaluator: &mut Evaluator, path: &Path) -> Option<MosfetSize> {
    let mut read = [None; 4];
    let mut ok = true;
    for (index, size) in Size::ALL.into_iter().enumerate() {
        let mut fields = path.fields.clone();
        fields.push(Spanned {
            value: size.keyword().to_string(),
            range: path.range,
        });
        let node = Node {
            expr: Expr::Parameter(fields),
            range: path.range,
        };
        match evaluator.position(&node).map(|evaluated| evaluated.value) {
            Some(Value::Int(value)) => read[index] = Some(value),
            _ => ok = false,
        }
    }
    if !ok {
        return None;
    }
    Some(
        MosfetSize::read(|size| {
            let index = Size::ALL.iter().position(|s| *s == size)?;
            read[index]
        })
        .expect("each field of a size read"),
    )
}

/// A dummy switch's ratio in the variant: as written, or read by its path as
/// `units.fraction` reads a `ledare.Ratio` (`Ratio::read`), refused where
/// its denominator isn't positive.
fn ratio(parameters: &DynamicMessage, ratio: &Ratio) -> Result<schematic_words::Ratio, Diagnostic> {
    let written_ratio = |numerator, denominator| {
        schematic_words::Ratio::new(numerator, denominator)
            .expect("a written ratio's denominator isn't 0, as reading holds it")
    };
    match ratio {
        Ratio::Int(value) => Ok(written_ratio(value.value, 1)),
        Ratio::Pair {
            numerator,
            denominator,
            ..
        } => Ok(written_ratio(*numerator, *denominator)),
        Ratio::Path(path) => {
            let (numerator, denominator) = read_ratio(parameters, path);
            schematic_words::Ratio::read(numerator, denominator).map_err(|refused| {
                Diagnostic::new(
                    path.range,
                    format!("`{}`: {refused}", written(path, path.fields.len())),
                )
            })
        }
    }
}

/// The numerator and the denominator of the `ledare.Ratio` at `path` of
/// `parameters`, each 0 where it, or a message along the path, is unset.
fn read_ratio(parameters: &DynamicMessage, path: &Path) -> (i64, i64) {
    let mut message = Some(parameters);
    for field in &path.fields {
        message = message.and_then(|message| {
            let descriptor = message.message_descriptor().field_by_name(&field.value)?;
            match message.field_by_number(descriptor.number()) {
                Some(Field::Message(inner)) => Some(inner),
                _ => None,
            }
        });
    }
    let field = |name: &str| -> i64 {
        message
            .and_then(|message| {
                let descriptor = message.message_descriptor().field_by_name(name)?;
                match message.field_by_number(descriptor.number()) {
                    Some(Field::I64(value)) => Some(*value),
                    _ => None,
                }
            })
            .unwrap_or(0)
    };
    (field("numerator"), field("denominator"))
}
