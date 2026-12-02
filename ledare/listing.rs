// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block lists for its checks, as a check's test reads it from its
//! arguments, as listing.py read it (proposals/done/layout_in_rust.md, step 16i):
//! the extracted `CheckExceptions`, `TransientFigures` and `EstimateReasons`
//! files that its `--listed`, `--listed-child`, `--transient-figures` and
//! `--estimates` arguments name (`listed`, `listed_children`,
//! `transient_figures`, `transient_figures_by_pdk`, `estimates`, `taken`),
//! with what is stale of what it takes (`stale`). A judge's crate (decisions/signoff.md, "No action's
//! program contains a test's judging code"), which the tests' programs and
//! the sign-off table link; its binding went with listing.py (16i-15k).
//!
//! Arguments, names, and refusal words are UTF-8 strings.

use std::collections::{HashMap, HashSet};

use buffa::DecodeOptions;
use exceptions_rust_proto::ledare::{CheckExceptions, EstimateReasons, TransientFigures};

/// A listed shortfall's reason and its pin (`Entry`): for a PDK figure, a
/// bound on its ratio; for redundant cuts and Us of diffusion, their count.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub why: String,
    pub at_most: Option<f64>,
}

/// A file of an argument that couldn't be read, as `locate` and
/// `read_bytes` raised it: its error (`cause`), and, of an OSError, which
/// listing.py took, its words; of another, which it let through, none.
#[derive(Debug)]
pub struct Unread<E> {
    pub cause: E,
    pub words: Option<String>,
}

/// What a file of an argument is, as its reader gives it: its path's words,
/// which a refusal of its bytes names, and its bytes.
pub type Read = (String, Vec<u8>);

/// The reader of the file at an argument's rlocation.
pub type Reader<'a, E> = dyn FnMut(&str) -> Result<Read, Unread<E>> + 'a;

/// How the reading of the arguments fails, each a ValueError as listing.py
/// raised it, its words: of itself; of a file that couldn't be read, `from`
/// its OSError, whose words end them, of the check and the rlocation; or of
/// a file that doesn't decode, `from` protobuf's DecodeError, its words
/// `decode`, of the check and the file's path; or the reader's own error,
/// which isn't an OSError, as it raised it.
#[derive(Debug)]
pub enum Failure<E> {
    Value(String),
    Unreadable {
        words: String,
        cause: E,
        check: String,
        rlocation: String,
    },
    Corrupt {
        words: String,
        decode: String,
        check: String,
        path: String,
    },
    Raised(E),
}

impl<E> Failure<E> {
    fn value(words: String) -> Self {
        Failure::Value(words)
    }
}

/// A dict of names as Python's keeps it: each once, in the order first
/// set, its value the last set.
#[derive(Clone, Debug, PartialEq)]
pub struct Dict<V> {
    pub items: Vec<(String, V)>,
    at: HashMap<String, usize>,
}

impl<V> Default for Dict<V> {
    fn default() -> Self {
        Dict::new()
    }
}

impl<V> Dict<V> {
    pub fn new() -> Self {
        Dict {
            items: Vec::new(),
            at: HashMap::new(),
        }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.at.contains_key(key)
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.at.get(key).map(|&k| &self.items[k].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.at.get(key).map(|&k| &mut self.items[k].1)
    }

    pub fn set(&mut self, key: &str, value: V) {
        match self.at.get(key) {
            Some(&k) => self.items[k].1 = value,
            None => {
                self.at.insert(key.to_owned(), self.items.len());
                self.items.push((key.to_owned(), value));
            }
        }
    }

    /// The value of `key`, set to `default()` where there is none, as a
    /// `defaultdict` gives it.
    pub fn entry(&mut self, key: &str, default: impl FnOnce() -> V) -> &mut V {
        if !self.at.contains_key(key) {
            self.set(key, default());
        }
        self.get_mut(key).expect("just set")
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The checks that a test reads, as it names them, in their order, each a
/// word of its code.
pub type Checks<'a> = &'a [&'a str];

/// Refuses a line of a check that the test doesn't read (`_check`).
fn known<E>(flag: &str, argument: &str, check: &str, checks: Checks<'_>) -> Result<(), Failure<E>> {
    if checks.contains(&check) {
        return Ok(());
    }
    let mut sorted: Vec<&str> = checks.to_vec();
    sorted.sort_unstable();
    Err(Failure::value(format!(
        "{flag}={argument} names {}, which this test doesn't read: it reads {}",
        ledare_literals::quoted(check),
        sorted.join(", ")
    )))
}

/// What the target lists for each of `checks`, empty where nothing, and why
/// each check that it opts out of has nothing to read, of `--listed`
/// arguments, "<check>|<rlocation>", each naming an extracted
/// `CheckExceptions` file, which `read` gives (`listed`).
pub type Listed = (Dict<Dict<Entry>>, Dict<String>);

pub fn listed<E>(
    arguments: &[&str],
    checks: Checks<'_>,
    read: &mut Reader<'_, E>,
) -> Result<Listed, Failure<E>> {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for check in checks {
        entries.set(check, Dict::new());
    }
    let mut opted_out: Dict<String> = Dict::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for &argument in arguments {
        let Some((check, rlocation)) = argument.split_once('|') else {
            return Err(Failure::value(format!(
                "--listed={argument} isn't <check>|<rlocation>"
            )));
        };
        if rlocation.is_empty() {
            return Err(Failure::value(format!(
                "--listed={argument} isn't <check>|<rlocation>"
            )));
        }
        known("--listed", argument, check, checks)?;
        if !seen.insert(check) {
            return Err(Failure::value(format!("--listed names {check} twice")));
        }
        let message = read_check_exceptions(rlocation, check, read)?;
        if message.check != check {
            return Err(Failure::value(format!(
                "--listed={argument} names {check}, but {rlocation} is for {}",
                ledare_literals::quoted(&message.check)
            )));
        }
        let listed = entries.get_mut(check).expect("a check that the test reads");
        for item in &message.items {
            if listed.contains(&item.name) {
                return Err(Failure::value(format!(
                    "--listed={argument} lists {check}'s {} twice",
                    item.name
                )));
            }
            listed.set(
                &item.name,
                Entry {
                    why: item.why.clone(),
                    at_most: item.at_most,
                },
            );
        }
        if let Some(why) = &message.unchecked_why {
            opted_out.set(check, why.clone());
        }
    }
    Ok((entries, opted_out))
}

/// The `CheckExceptions` of the file at `rlocation`, `check`'s
/// (`_read_check_exceptions`).
fn read_check_exceptions<E>(
    rlocation: &str,
    check: &str,
    read: &mut Reader<'_, E>,
) -> Result<CheckExceptions, Failure<E>> {
    let (path, raw) = read(rlocation).map_err(|unread| match unread.words {
        Some(words) => Failure::Unreadable {
            words: format!("cannot read CheckExceptions for {check} from {rlocation}: {words}"),
            cause: unread.cause,
            check: check.to_owned(),
            rlocation: rlocation.to_owned(),
        },
        None => Failure::Raised(unread.cause),
    })?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&raw)
        .map_err(|_| {
            let decode = "Error parsing message with type 'ledare.CheckExceptions'".to_string();
            Failure::Corrupt {
                words: format!("corrupt CheckExceptions for {check} in {path}: {decode}"),
                decode,
                check: check.to_owned(),
                path,
            }
        })
}

/// What a parent's children list, by the child's target, and why each
/// opts out, of each that opts out of any, of `--listed-child` arguments,
/// "<target>|<check>|<rlocation>" (`listed_children`).
pub type Children = (Dict<Dict<Dict<Entry>>>, Dict<Dict<String>>);

pub fn listed_children<E>(
    arguments: &[&str],
    checks: Checks<'_>,
    read: &mut Reader<'_, E>,
) -> Result<Children, Failure<E>> {
    let mut by_target: Dict<Vec<&str>> = Dict::new();
    for &argument in arguments {
        let Some((target, rest)) = argument.split_once('|') else {
            return Err(Failure::value(format!(
                "--listed-child={argument} isn't <target>|<check>|<rlocation>"
            )));
        };
        if target.is_empty() {
            return Err(Failure::value(format!(
                "--listed-child={argument} isn't <target>|<check>|<rlocation>"
            )));
        }
        by_target.entry(target, Vec::new).push(rest);
    }
    let mut entries: Dict<Dict<Dict<Entry>>> = Dict::new();
    let mut unchecked: Dict<Dict<String>> = Dict::new();
    for (target, rest) in &by_target.items {
        let (found, opted_out) = listed(rest, checks, read)?;
        entries.set(target, found);
        if !opted_out.is_empty() {
            unchecked.set(target, opted_out);
        }
    }
    Ok((entries, unchecked))
}

/// The block's own figures in place of Ledare's estimates of a check's
/// figures, by PDK, then estimate, then figure, "" of an estimate that has
/// one.
pub type Figures = Dict<Dict<Dict<f64>>>;

/// What a block takes of Ledare's estimates, with why, by PDK, of its
/// extraction's files of them (`Estimates`): why it declines each that it
/// declines, why it overrides each that it overrides, by estimate, and of a
/// check's figures, its own figures, by estimate, then figure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estimates {
    pub declined: Dict<Dict<String>>,
    pub overridden: Dict<Dict<String>>,
    pub figures: Figures,
}

/// The `EstimateReasons` of the file at `rlocation`.
fn read_estimate_reasons<E>(
    rlocation: &str,
    read: &mut Reader<'_, E>,
) -> Result<EstimateReasons, Failure<E>> {
    let (path, raw) = read(rlocation).map_err(|unread| match unread.words {
        Some(words) => Failure::Unreadable {
            words: format!("cannot read EstimateReasons from {rlocation}: {words}"),
            cause: unread.cause,
            check: "estimates".to_owned(),
            rlocation: rlocation.to_owned(),
        },
        None => Failure::Raised(unread.cause),
    })?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&raw)
        .map_err(|_| {
            let decode = "Error parsing message with type 'ledare.EstimateReasons'".to_string();
            Failure::Corrupt {
                words: format!("corrupt EstimateReasons in {path}: {decode}"),
                decode,
                check: "estimates".to_owned(),
                path,
            }
        })
}

/// What the block takes of Ledare's estimates, by PDK, of `--estimates`
/// arguments, "<pdk>|<rlocation>", each naming its extraction's
/// `EstimateReasons` file of what the reader reads on the process, which
/// `read` gives (`name_exceptions_extract`, ledare/ledare.bzl): a process
/// named twice, an estimate taken twice on one, and a figure of an estimate
/// that the block doesn't override, which no extraction writes, refused.
pub fn estimates<E>(arguments: &[&str], read: &mut Reader<'_, E>) -> Result<Estimates, Failure<E>> {
    let mut found = Estimates::default();
    let mut seen: HashSet<&str> = HashSet::new();
    for &argument in arguments {
        let Some((pdk, rlocation)) = argument.split_once('|') else {
            return Err(Failure::value(format!(
                "--estimates={argument} isn't <pdk>|<rlocation>"
            )));
        };
        if pdk.is_empty() || rlocation.is_empty() {
            return Err(Failure::value(format!(
                "--estimates={argument} isn't <pdk>|<rlocation>"
            )));
        }
        if !seen.insert(pdk) {
            return Err(Failure::value(format!("--estimates names {pdk} twice")));
        }
        let message = read_estimate_reasons(rlocation, read)?;
        let twice = |estimate: &str| {
            Failure::value(format!(
                "--estimates={argument} takes {estimate} on {pdk} twice"
            ))
        };
        let declined = found.declined.entry(pdk, Dict::new);
        for decline in &message.declined {
            if declined.contains(&decline.estimate) {
                return Err(twice(&decline.estimate));
            }
            declined.set(&decline.estimate, decline.why.clone());
        }
        let declined: HashSet<String> = declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let overridden = found.overridden.entry(pdk, Dict::new);
        let figures = found.figures.entry(pdk, Dict::new);
        for over in &message.overridden {
            if overridden.contains(&over.estimate) || declined.contains(&over.estimate) {
                return Err(twice(&over.estimate));
            }
            overridden.set(&over.estimate, over.why.clone());
            if over.figures.is_empty() {
                continue;
            }
            let given = figures.entry(&over.estimate, Dict::new);
            for figure in &over.figures {
                if given.contains(&figure.name) {
                    let named = if figure.name.is_empty() {
                        "figure"
                    } else {
                        &figure.name
                    };
                    return Err(Failure::value(format!(
                        "--estimates={argument} gives {}'s {named} on {pdk} twice",
                        over.estimate
                    )));
                }
                given.set(&figure.name, figure.value);
            }
        }
    }
    Ok(found)
}

/// What a block takes of Ledare's estimates of a check's figures on a
/// process (`Taken`): why it declines each that it declines, why it
/// overrides each that it overrides, and its own figures, by estimate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    pub declined: Dict<String>,
    pub overridden: Dict<String>,
    pub figures: Dict<Dict<f64>>,
}

impl Taken {
    /// What the block takes of the estimates of `names` alone (`Taken.of`).
    pub fn of(&self, names: &HashSet<String>) -> Taken {
        fn kept<V: Clone>(dict: &Dict<V>, names: &HashSet<String>) -> Dict<V> {
            let mut out = Dict::new();
            for (name, value) in &dict.items {
                if names.contains(name) {
                    out.set(name, value.clone());
                }
            }
            out
        }
        Taken {
            declined: kept(&self.declined, names),
            overridden: kept(&self.overridden, names),
            figures: kept(&self.figures, names),
        }
    }
}

impl Estimates {
    /// What the block takes on `pdk`, none where it takes none there.
    pub fn on(&self, pdk: &str) -> Taken {
        Taken {
            declined: self.declined.get(pdk).cloned().unwrap_or_default(),
            overridden: self.overridden.get(pdk).cloned().unwrap_or_default(),
            figures: self.figures.get(pdk).cloned().unwrap_or_default(),
        }
    }
}

/// What the block takes of Ledare's estimates on `pdk`, of its
/// `--estimates` arguments (`estimates`), which `read` gives.
pub fn taken<E>(
    arguments: &[&str],
    pdk: &str,
    read: &mut Reader<'_, E>,
) -> Result<Taken, Failure<E>> {
    Ok(estimates(arguments, read)?.on(pdk))
}

/// What is wrong with what a target takes of Ledare's estimates that
/// `check`'s report says it held, `held`, by estimate, each with whether the
/// check held any item to it, as the truth of its count (`stale`).
pub fn stale(taken: &Taken, held: &Dict<bool>, check: &str, pdk: &str) -> Vec<String> {
    let mut names: Vec<&str> = taken
        .declined
        .items
        .iter()
        .chain(taken.overridden.items.iter())
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut problems = Vec::new();
    for name in names {
        let how = if taken.declined.contains(name) {
            "declines"
        } else {
            "overrides"
        };
        match held.get(name) {
            None => problems.push(format!(
                "the target {how} {name} on {pdk}, which the {check} check didn't hold: remove it"
            )),
            Some(false) => problems.push(format!(
                "the target {how} {name} on {pdk}, but the {check} check held nothing in the \
                 block to it: remove it"
            )),
            Some(true) => {}
        }
    }
    problems
}

/// A block's own figure for the transients of a class of its devices
/// (`TransientFigure`).
#[derive(Clone, Debug, PartialEq)]
pub struct TransientFigure {
    pub peak: f64,
    pub duty: f64,
    pub why: String,
}

/// The `TransientFigures` of the file at `rlocation`.
fn read_transient_figures<E>(
    rlocation: &str,
    read: &mut Reader<'_, E>,
) -> Result<TransientFigures, Failure<E>> {
    let (path, raw) = read(rlocation).map_err(|unread| match unread.words {
        Some(words) => Failure::Unreadable {
            words: format!("cannot read TransientFigures from {rlocation}: {words}"),
            cause: unread.cause,
            check: "transient_figures".to_owned(),
            rlocation: rlocation.to_owned(),
        },
        None => Failure::Raised(unread.cause),
    })?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&raw)
        .map_err(|_| {
            let decode = "Error parsing message with type 'ledare.TransientFigures'".to_string();
            Failure::Corrupt {
                words: format!("corrupt TransientFigures in {path}: {decode}"),
                decode,
                check: "transient_figures".to_owned(),
                path,
            }
        })
}

/// The block's own figures for its devices' transients on one process, by
/// device class, of `--transient-figures` arguments, "<rlocation>", each
/// naming an extracted `TransientFigures` file, which `read` gives.
pub fn transient_figures<E>(
    arguments: &[&str],
    read: &mut Reader<'_, E>,
) -> Result<Dict<TransientFigure>, Failure<E>> {
    let mut found: Dict<TransientFigure> = Dict::new();
    for &rlocation in arguments {
        if rlocation.is_empty() {
            return Err(Failure::value(
                "--transient-figures= names no file".to_owned(),
            ));
        }
        let message = read_transient_figures(rlocation, read)?;
        for figure in &message.figures {
            if found.contains(&figure.device_class) {
                return Err(Failure::value(format!(
                    "--transient-figures={rlocation} names {} twice",
                    figure.device_class
                )));
            }
            found.set(
                &figure.device_class,
                TransientFigure {
                    peak: figure.peak,
                    duty: figure.duty,
                    why: figure.why.clone(),
                },
            );
        }
    }
    Ok(found)
}

/// The block's own figures for its devices' transients, by PDK, then device
/// class, of `--transient-figures` arguments, "<pdk>|<rlocation>", each
/// naming an extracted `TransientFigures` file, which `read` gives.
pub fn transient_figures_by_pdk<E>(
    arguments: &[&str],
    read: &mut Reader<'_, E>,
) -> Result<Dict<Dict<TransientFigure>>, Failure<E>> {
    let mut found: Dict<Dict<TransientFigure>> = Dict::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for &argument in arguments {
        let Some((pdk, rlocation)) = argument.split_once('|') else {
            return Err(Failure::value(format!(
                "--transient-figures={argument} isn't <pdk>|<rlocation>"
            )));
        };
        if pdk.is_empty() || rlocation.is_empty() {
            return Err(Failure::value(format!(
                "--transient-figures={argument} isn't <pdk>|<rlocation>"
            )));
        }
        if !seen.insert(pdk) {
            return Err(Failure::value(format!(
                "--transient-figures names {pdk} twice"
            )));
        }
        let message = read_transient_figures(rlocation, read)?;
        let by = found.entry(pdk, Dict::new);
        for figure in &message.figures {
            if by.contains(&figure.device_class) {
                return Err(Failure::value(format!(
                    "--transient-figures={argument} names {} on {pdk} twice",
                    figure.device_class
                )));
            }
            by.set(
                &figure.device_class,
                TransientFigure {
                    peak: figure.peak,
                    duty: figure.duty,
                    why: figure.why.clone(),
                },
            );
        }
    }
    Ok(found)
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
