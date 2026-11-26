//! What a block lists for its checks, as a check's test reads it from its
//! arguments (ledare/listing.py; proposals/layout_in_rust.md, step 16i):
//! the extracted `CheckExceptions` files that its `--listed` and
//! `--listed-child` arguments name (`listed`, `listed_children`), and its
//! `--declined-estimate`, `--estimate-override`, `--estimate-figure` and
//! `--transient-figure` arguments (`declined`, `overridden`, `figures`,
//! `taken`, `transient_figures`), with what is stale of what it takes
//! (`stale`). A judge's crate (decisions/verification.md, "No action's
//! program contains a test's judging code"), whose binding, `ledare._listing`,
//! listing.py gives until the tests' program is Rust (16i-15).
//!
//! An argument is a str's code points, as `str.encode("utf-8",
//! "surrogatepass")` writes them: UTF-8, a lone surrogate, which Python's
//! `sys.argv` decodes of a byte that its filesystem's encoding doesn't read,
//! written as its three bytes; and what the crate says, a refusal's words,
//! an entry's name, is a str so written, which the binding decodes so, so
//! that each is the str that listing.py gave, whatever the filesystem's
//! encoding. A check's own name is a word of the test's code.

use std::collections::{HashMap, HashSet};

use buffa::DecodeOptions;
use exceptions_rust_proto::ledare::CheckExceptions;
/// A str's code points, as `encode("utf-8", "surrogatepass")` writes them.
pub type Bytes = Vec<u8>;

/// A listed shortfall's reason and its pin (`Entry`): for a PDK figure, a
/// bound on its ratio; for redundant cuts and Us of diffusion, their count.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub why: String,
    pub at_most: Option<f64>,
}

/// A file of an argument that couldn't be read, as `locate` and
/// `read_bytes` raised it: its error, the binding's (`cause`), and, of an
/// OSError, which listing.py took, its words, `str()` of it; of another,
/// which it let through, none.
#[derive(Debug)]
pub struct Unread<E> {
    pub cause: E,
    pub words: Option<Bytes>,
}

/// What a file of an argument is, as its reader gives it: its path's words,
/// as `str()` of the path gives them, which a refusal of its bytes names,
/// and its bytes. The binding gives none, and names the path itself, as
/// listing.py named it only there.
pub type Read = (Bytes, Vec<u8>);

/// The reader of the file at an argument's rlocation.
pub type Reader<'a, E> = dyn FnMut(&[u8]) -> Result<Read, Unread<E>> + 'a;

/// How the reading of the arguments fails, each a ValueError as listing.py
/// raised it, its words: of itself; of a file that couldn't be read, `from`
/// its OSError, whose words end them, of the check and the rlocation; or of
/// a file that doesn't decode, `from` protobuf's DecodeError, its words
/// `decode`, of the check and the file's path; or the reader's own error,
/// which isn't an OSError, as it raised it. The parts are the binding's, of
/// which listing.py raises the ValueError, its chain Python's own.
#[derive(Debug)]
pub enum Failure<E> {
    Value(Bytes),
    Unreadable {
        words: Bytes,
        cause: E,
        check: Bytes,
        rlocation: Bytes,
    },
    Corrupt {
        words: Bytes,
        decode: String,
        check: Bytes,
        path: Bytes,
    },
    Raised(E),
}

impl<E> Failure<E> {
    fn value(words: Bytes) -> Self {
        Failure::Value(words)
    }
}

/// `parts` joined, each the bytes of its words.
fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// `bytes` partitioned at their first `separator`, as `str.partition` does:
/// before it, whether there is one, and after it.
fn partition(bytes: &[u8], separator: u8) -> (&[u8], bool, &[u8]) {
    match bytes.iter().position(|&b| b == separator) {
        Some(at) => (&bytes[..at], true, &bytes[at + 1..]),
        None => (bytes, false, &[]),
    }
}

/// `bytes` split at `separator`, at most `splits` times, as
/// `str.split(separator, splits)` does; every time where None.
fn split(bytes: &[u8], separator: u8, splits: Option<usize>) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut rest = bytes;
    loop {
        if splits.is_some_and(|n| out.len() == n) {
            break;
        }
        match rest.iter().position(|&b| b == separator) {
            Some(at) => {
                out.push(&rest[..at]);
                rest = &rest[at + 1..];
            }
            None => break,
        }
    }
    out.push(rest);
    out
}

/// The code points of `bytes`, a str as `encode("utf-8", "surrogatepass")`
/// writes it, by which Python's `sorted` orders strs: UTF-8 whose lone
/// surrogates are their three bytes. A byte of no code point, which no str
/// writes, is read as U+DC00 plus it.
pub fn code_points(bytes: &[u8]) -> Vec<u32> {
    let continued = |at: usize| bytes.get(at).is_some_and(|b| b & 0xC0 == 0x80);
    let low = |at: usize| u32::from(bytes[at] & 0x3F);
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let lead = bytes[at];
        let found = match lead {
            0x00..=0x7F => Some((u32::from(lead), 1)),
            0xC2..=0xDF if continued(at + 1) => {
                Some(((u32::from(lead & 0x1F) << 6) | low(at + 1), 2))
            }
            0xE0..=0xEF if continued(at + 1) && continued(at + 2) => {
                let point = (u32::from(lead & 0x0F) << 12) | (low(at + 1) << 6) | low(at + 2);
                (point >= 0x800).then_some((point, 3))
            }
            0xF0..=0xF4 if continued(at + 1) && continued(at + 2) && continued(at + 3) => {
                let point = (u32::from(lead & 0x07) << 18)
                    | (low(at + 1) << 12)
                    | (low(at + 2) << 6)
                    | low(at + 3);
                (0x10000..=0x10FFFF).contains(&point).then_some((point, 4))
            }
            _ => None,
        };
        let (point, length) = found.unwrap_or((0xDC00 + u32::from(lead), 1));
        out.push(point);
        at += length;
    }
    out
}

/// The str of `bytes`, written as `code_points` reads them, where it holds
/// no lone surrogate.
pub fn text(bytes: &[u8]) -> Option<String> {
    code_points(bytes).into_iter().map(char::from_u32).collect()
}

/// Python's `repr` of the str of `bytes` (`code_points`): quoted in single
/// quotes unless it holds one and no double one, the backslash and the
/// quote escaped, and every other character as `python_format::repr`
/// writes it, a lone surrogate as `\udXXX`.
pub fn repr(bytes: &[u8]) -> String {
    let points = code_points(bytes);
    let has = |c: char| points.contains(&u32::from(c));
    let quote = if has('\'') && !has('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push(quote);
    for point in points {
        match char::from_u32(point) {
            None => out.push_str(&format!("\\u{point:04x}")),
            Some(c) if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            Some(c @ ('\'' | '"')) => out.push(c),
            Some(c) => {
                let shown = python_format::repr(&c.to_string());
                out.push_str(&shown[1..shown.len() - 1]);
            }
        }
    }
    out.push(quote);
    out
}

/// A dict of names as Python's keeps it: each once, in the order first
/// set, its value the last set.
#[derive(Clone, Debug, PartialEq)]
pub struct Dict<V> {
    pub items: Vec<(Bytes, V)>,
    at: HashMap<Bytes, usize>,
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

    pub fn contains(&self, key: &[u8]) -> bool {
        self.at.contains_key(key)
    }

    pub fn get(&self, key: &[u8]) -> Option<&V> {
        self.at.get(key).map(|&k| &self.items[k].1)
    }

    pub fn get_mut(&mut self, key: &[u8]) -> Option<&mut V> {
        self.at.get(key).map(|&k| &mut self.items[k].1)
    }

    pub fn set(&mut self, key: &[u8], value: V) {
        match self.at.get(key) {
            Some(&k) => self.items[k].1 = value,
            None => {
                self.at.insert(key.to_vec(), self.items.len());
                self.items.push((key.to_vec(), value));
            }
        }
    }

    /// The value of `key`, set to `default()` where there is none, as a
    /// `defaultdict` gives it.
    pub fn entry(&mut self, key: &[u8], default: impl FnOnce() -> V) -> &mut V {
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

/// A check's name as a key of the arguments' bytes.
fn key(check: &str) -> &[u8] {
    check.as_bytes()
}

/// Refuses a line of a check that the test doesn't read (`_check`).
fn known<E>(
    flag: &str,
    argument: &[u8],
    check: &[u8],
    checks: Checks<'_>,
) -> Result<(), Failure<E>> {
    if checks.iter().any(|c| key(c) == check) {
        return Ok(());
    }
    let mut sorted: Vec<&str> = checks.to_vec();
    sorted.sort_by_key(|c| code_points(c.as_bytes()));
    Err(Failure::value(cat(&[
        flag.as_bytes(),
        b"=",
        argument,
        b" names ",
        repr(check).as_bytes(),
        b", which this test doesn't read: it reads ",
        sorted.join(", ").as_bytes(),
    ])))
}

/// What the target lists for each of `checks`, empty where nothing, and why
/// each check that it opts out of has nothing to read, of `--listed`
/// arguments, "<check>|<rlocation>", each naming an extracted
/// `CheckExceptions` file, which `read` gives (`listed`).
pub type Listed = (Dict<Dict<Entry>>, Dict<String>);

pub fn listed<E>(
    arguments: &[&[u8]],
    checks: Checks<'_>,
    read: &mut Reader<'_, E>,
) -> Result<Listed, Failure<E>> {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for check in checks {
        entries.set(key(check), Dict::new());
    }
    let mut opted_out: Dict<String> = Dict::new();
    let mut seen: HashSet<&[u8]> = HashSet::new();
    for &argument in arguments {
        let (check, separator, rlocation) = partition(argument, b'|');
        if !separator || rlocation.is_empty() {
            return Err(Failure::value(cat(&[
                b"--listed=",
                argument,
                b" isn't <check>|<rlocation>",
            ])));
        }
        known("--listed", argument, check, checks)?;
        if !seen.insert(check) {
            return Err(Failure::value(cat(&[b"--listed names ", check, b" twice"])));
        }
        let message = read_check_exceptions(rlocation, check, read)?;
        if message.check.as_bytes() != check {
            return Err(Failure::value(cat(&[
                b"--listed=",
                argument,
                b" names ",
                check,
                b", but ",
                rlocation,
                b" is for ",
                python_format::repr(&message.check).as_bytes(),
            ])));
        }
        let listed = entries.get_mut(check).expect("a check that the test reads");
        for item in &message.items {
            if listed.contains(item.name.as_bytes()) {
                return Err(Failure::value(cat(&[
                    b"--listed=",
                    argument,
                    b" lists ",
                    check,
                    b"'s ",
                    item.name.as_bytes(),
                    b" twice",
                ])));
            }
            listed.set(
                item.name.as_bytes(),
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
    rlocation: &[u8],
    check: &[u8],
    read: &mut Reader<'_, E>,
) -> Result<CheckExceptions, Failure<E>> {
    let (path, raw) = read(rlocation).map_err(|unread| match unread.words {
        Some(words) => Failure::Unreadable {
            words: cat(&[
                b"cannot read CheckExceptions for ",
                check,
                b" from ",
                rlocation,
                b": ",
                &words,
            ]),
            cause: unread.cause,
            check: check.to_vec(),
            rlocation: rlocation.to_vec(),
        },
        None => Failure::Raised(unread.cause),
    })?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&raw)
        .map_err(|_| {
            let decode = "Error parsing message with type 'ledare.CheckExceptions'".to_string();
            Failure::Corrupt {
                words: cat(&[
                    b"corrupt CheckExceptions for ",
                    check,
                    b" in ",
                    &path,
                    b": ",
                    decode.as_bytes(),
                ]),
                decode,
                check: check.to_vec(),
                path: path.clone(),
            }
        })
}

/// What a parent's children list, by the child's target, and why each
/// opts out, of each that opts out of any, of `--listed-child` arguments,
/// "<target>|<check>|<rlocation>" (`listed_children`).
pub type Children = (Dict<Dict<Dict<Entry>>>, Dict<Dict<String>>);

pub fn listed_children<E>(
    arguments: &[&[u8]],
    checks: Checks<'_>,
    read: &mut Reader<'_, E>,
) -> Result<Children, Failure<E>> {
    let mut by_target: Dict<Vec<&[u8]>> = Dict::new();
    for &argument in arguments {
        let (target, separator, rest) = partition(argument, b'|');
        if !separator || target.is_empty() {
            return Err(Failure::value(cat(&[
                b"--listed-child=",
                argument,
                b" isn't <target>|<check>|<rlocation>",
            ])));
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

/// Why the block declines each of Ledare's estimates that it declines, of
/// `--declined-estimate` arguments, "<estimate>|<why>" (`declined`).
pub fn declined(arguments: &[&[u8]]) -> Result<Dict<Bytes>, Bytes> {
    let mut found = Dict::new();
    for &argument in arguments {
        let (estimate, separator, why) = partition(argument, b'|');
        if !separator || estimate.is_empty() {
            return Err(cat(&[
                b"--declined-estimate=",
                argument,
                b" isn't <estimate>|<why>",
            ]));
        }
        if found.contains(estimate) {
            return Err(cat(&[b"--declined-estimate names ", estimate, b" twice"]));
        }
        found.set(estimate, why.to_vec());
    }
    Ok(found)
}

/// Why the block gives its own figure in place of each of Ledare's
/// estimates that it overrides, by PDK, then estimate, of
/// `--estimate-override` arguments, "<pdk>|<estimate>|<why>" (`overridden`).
pub fn overridden(arguments: &[&[u8]]) -> Result<Dict<Dict<Bytes>>, Bytes> {
    let mut found: Dict<Dict<Bytes>> = Dict::new();
    for &argument in arguments {
        let fields = split(argument, b'|', Some(2));
        if fields.len() != 3 || fields[0].is_empty() || fields[1].is_empty() {
            return Err(cat(&[
                b"--estimate-override=",
                argument,
                b" isn't <pdk>|<estimate>|<why>",
            ]));
        }
        let (pdk, estimate, why) = (fields[0], fields[1], fields[2]);
        let by = found.entry(pdk, Dict::new);
        if by.contains(estimate) {
            return Err(cat(&[
                b"--estimate-override names ",
                estimate,
                b" on ",
                pdk,
                b" twice",
            ]));
        }
        by.set(estimate, why.to_vec());
    }
    Ok(found)
}

/// `float(text)` of an argument's str, as Python's `float` reads it; its
/// ValueError's words where it refuses it, as of a lone surrogate.
fn float(text: &[u8]) -> Result<f64, Bytes> {
    let refused = || format!("could not convert string to float: {}", repr(text)).into_bytes();
    let text = self::text(text).ok_or_else(refused)?;
    python_float::parse(&text).ok_or_else(refused)
}

/// The block's own figures in place of Ledare's estimates of a check's
/// figures, by PDK, then estimate, then figure, "" of an estimate that has
/// one, of `--estimate-figure` arguments,
/// "<pdk>|<estimate>|<figure>|<value>" (`figures`).
pub type Figures = Dict<Dict<Dict<f64>>>;

pub fn figures(arguments: &[&[u8]]) -> Result<Figures, Bytes> {
    let mut found: Figures = Dict::new();
    for &argument in arguments {
        let fields = split(argument, b'|', None);
        if fields.len() != 4 || fields[0].is_empty() || fields[1].is_empty() {
            return Err(cat(&[
                b"--estimate-figure=",
                argument,
                b" isn't <pdk>|<estimate>|<figure>|<value>",
            ]));
        }
        let (pdk, estimate, figure, value) = (fields[0], fields[1], fields[2], fields[3]);
        let given = found.entry(pdk, Dict::new).entry(estimate, Dict::new);
        if given.contains(figure) {
            let named: &[u8] = if figure.is_empty() { b"figure" } else { figure };
            return Err(cat(&[
                b"--estimate-figure names ",
                estimate,
                b"'s ",
                named,
                b" on ",
                pdk,
                b" twice",
            ]));
        }
        given.set(figure, float(value)?);
    }
    Ok(found)
}

/// What a block takes of Ledare's estimates of a check's figures on a
/// process (`Taken`): why it declines each that it declines, why it
/// overrides each that it overrides, and its own figures, by estimate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    pub declined: Dict<Bytes>,
    pub overridden: Dict<Bytes>,
    pub figures: Dict<Dict<f64>>,
}

impl Taken {
    /// What the block takes of the estimates of `names` alone (`Taken.of`).
    pub fn of(&self, names: &HashSet<Bytes>) -> Taken {
        fn kept<V: Clone>(dict: &Dict<V>, names: &HashSet<Bytes>) -> Dict<V> {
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

/// What the block takes of Ledare's estimates on `pdk`, of its
/// `--declined-estimate`, `--estimate-override` and `--estimate-figure`
/// arguments (`taken`): a ValueError's words where a figure has no
/// override, or an argument is refused, in that order: the figures, then the
/// overrides, then the declines.
pub fn taken(
    declined_arguments: &[&[u8]],
    overridden_arguments: &[&[u8]],
    figure_arguments: &[&[u8]],
    pdk: &[u8],
) -> Result<Taken, Bytes> {
    let found = figures(figure_arguments)?
        .get(pdk)
        .cloned()
        .unwrap_or_default();
    let whys = overridden(overridden_arguments)?
        .get(pdk)
        .cloned()
        .unwrap_or_default();
    let mut stray: Vec<&Bytes> = found
        .items
        .iter()
        .map(|(name, _)| name)
        .filter(|name| !whys.contains(name))
        .collect();
    if !stray.is_empty() {
        stray.sort_by_key(|name| code_points(name));
        stray.dedup();
        let names: Vec<&[u8]> = stray.iter().map(|n| n.as_slice()).collect();
        return Err(cat(&[
            &names.join(&b", "[..]),
            b" on ",
            pdk,
            b" has a figure without its --estimate-override",
        ]));
    }
    Ok(Taken {
        declined: declined(declined_arguments)?,
        overridden: whys,
        figures: found,
    })
}

/// What is wrong with what a target takes of Ledare's estimates that
/// `check`'s report says it held, `held`, by estimate, each with whether the
/// check held any item to it, as the truth of its count (`stale`).
pub fn stale(taken: &Taken, held: &Dict<bool>, check: &[u8], pdk: &[u8]) -> Vec<Bytes> {
    let mut names: Vec<&Bytes> = taken
        .declined
        .items
        .iter()
        .chain(taken.overridden.items.iter())
        .map(|(name, _)| name)
        .collect();
    names.sort_by_key(|name| code_points(name));
    names.dedup();
    let mut problems = Vec::new();
    for name in names {
        let how: &[u8] = if taken.declined.contains(name) {
            b"declines"
        } else {
            b"overrides"
        };
        match held.get(name) {
            None => problems.push(cat(&[
                b"the target ",
                how,
                b" ",
                name,
                b" on ",
                pdk,
                b", which the ",
                check,
                b" check didn't hold: remove it",
            ])),
            Some(false) => problems.push(cat(&[
                b"the target ",
                how,
                b" ",
                name,
                b" on ",
                pdk,
                b", but the ",
                check,
                b" check held nothing in the block to it: remove it",
            ])),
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
    pub why: Bytes,
}

/// The block's own figures for its devices' transients, by PDK, then device
/// class, of `--transient-figure` arguments,
/// "<pdk>|<class>|<peak>|<duty>|<why>" (`transient_figures`).
pub fn transient_figures(arguments: &[&[u8]]) -> Result<Dict<Dict<TransientFigure>>, Bytes> {
    let mut found: Dict<Dict<TransientFigure>> = Dict::new();
    for &argument in arguments {
        let fields = split(argument, b'|', Some(4));
        if fields.len() != 5 || fields[0].is_empty() || fields[1].is_empty() {
            return Err(cat(&[
                b"--transient-figure=",
                argument,
                b" isn't <pdk>|<class>|<peak>|<duty>|<why>",
            ]));
        }
        let (pdk, class) = (fields[0], fields[1]);
        let by = found.entry(pdk, Dict::new);
        if by.contains(class) {
            return Err(cat(&[
                b"--transient-figure names ",
                class,
                b" on ",
                pdk,
                b" twice",
            ]));
        }
        let figure = TransientFigure {
            peak: float(fields[2])?,
            duty: float(fields[3])?,
            why: fields[4].to_vec(),
        };
        by.set(class, figure);
    }
    Ok(found)
}

/// The bytes of a message's string, which protobuf holds as UTF-8.
pub fn of_str(text: &str) -> &[u8] {
    text.as_bytes()
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
