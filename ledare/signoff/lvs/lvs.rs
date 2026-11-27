//! LVS of a block's layout against its schematic, as LVS's program runs it
//! (lvs_main.rs), which lvs_check.py's `lvs_report`, mim_sizes.py and
//! eda.py's extraction for LVS were (proposals/layout_in_rust.md, step
//! 11a): Magic's extraction of the GDS's top cell for LVS, its diodes'
//! sizes made the netlists' (`extract`, `in_netlist_units`); netgen's
//! comparison of it with the subcircuit of the cell's name in the
//! schematic's netlist (eda.rs's `lvs`); and the MIM capacitors' sizes,
//! which netgen's setups take the PDKs' MIM cells for black boxes of, so
//! that its verdict says nothing of them, compared by Ledare's own reading
//! (`unlike`); in the report that LVS's action writes (`lvs_report`).
//!
//! Each subcircuit of the reference, a module, has its MIM capacitors by
//! their class, the nets of their terminals, a and b in order, and their
//! width and length, each counted as many times as its `m`; and so does the
//! extracted cell of the module's name, as Magic extracts them, width along
//! x in the cell's own frame, its nets named as the schematic's by the
//! cell's labels, and as the reference states them, a capacitor that its
//! cell turns a quarter with its width and length swapped
//! (layout/turned.py). The two must be the same, capacitor by capacitor on
//! its nets, so that two capacitors that exchange their sizes differ; and
//! a module with MIM capacitors whose cell Magic didn't extract can't be
//! compared, which is a difference too.
//!
//! The netlists are read as the Python read them: their text, UTF-8, its
//! line ends made "\n", its lines split, its words parted and their case
//! folded as Python's `str` does, each number read as Python's `float` or
//! as external_spice.py's `number`, rounded half to even as `round` does,
//! and each count an int of any size, as Python's are. What the Python
//! raised, it gives as its class and words (`eda::Raised`).

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use eda::{Failure, Raised, ToolError};
use lvs_report_rust_proto::ledare::LvsReport;
use num_bigint::BigInt;
use pdk_rust_proto::ledare::{CapacitorClass, DiodeSpice, Pdk};
use sha2::{Digest, Sha256};

#[cfg(test)]
#[path = "lvs_tests.rs"]
mod tests;

/// The tools that LVS runs and where they find their files: Magic and
/// netgen, the runfiles' variables that they run with, and the PDK's root.
pub struct Tools {
    pub magic: PathBuf,
    pub netgen: PathBuf,
    pub runfiles: Vec<(OsString, OsString)>,
    pub pdk_root: PathBuf,
}

/// Python's ValueError of `words`.
fn value_error(words: String) -> Raised {
    Raised {
        class: "ValueError",
        words,
    }
}

/// The SHA-256 of the file `gds`, in hex, which ties an LVS report and an
/// extracted netlist to the layout that they are of (eda.py's
/// `gds_sha256`).
pub fn gds_sha256(gds: &Path) -> Result<String, Raised> {
    let bytes = std::fs::read(gds).map_err(|error| eda::os_raised(&error, gds))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Compares the top cell of `gds` with the subcircuit of the same name in
/// `spice`, in `workdir`: by netgen, and the MIM capacitors' sizes, which
/// netgen takes for black boxes, in each cell's frame by Ledare's own
/// reading (`unlike`), whose differences fail the sizes too
/// (lvs_check.py's `lvs_report`).
pub fn lvs_report(
    tools: &Tools,
    pdk: &Pdk,
    gds: &Path,
    spice: &Path,
    workdir: &Path,
) -> Result<LvsReport, Failure> {
    let sha256 = gds_sha256(gds).map_err(Failure::Raised)?;
    let (cell, netlist) = extract(tools, pdk, gds, workdir)?;
    let found = eda::lvs(
        &tools.netgen,
        &tools.runfiles,
        &tools.pdk_root,
        &pdk.verification.netgen_setup,
        (&netlist, &cell),
        (spice, &cell),
        workdir,
    )?;
    let layout = eda::read_text(&netlist).map_err(Failure::Raised)?;
    let reference = eda::read_text(spice).map_err(Failure::Raised)?;
    let unlike_sizes = unlike(&layout, &reference, pdk).map_err(Failure::Raised)?;
    Ok(LvsReport {
        cell,
        pdk: pdk.name.clone(),
        netlists_match: found.netlists_match,
        properties_match: found.properties_match && unlike_sizes.is_empty(),
        result: found.result,
        gds_sha256: sha256,
        unlike_sizes,
        ..Default::default()
    })
}

/// Extracts the top cell of `gds` as a netlist for LVS, `extracted.spice`
/// in `workdir`, its diodes' sizes in the netlists' units
/// (`in_netlist_units`): the cell's name and the netlist (eda.py's
/// `extract`).
pub fn extract(
    tools: &Tools,
    pdk: &Pdk,
    gds: &Path,
    workdir: &Path,
) -> Result<(String, PathBuf), Failure> {
    let netlist = workdir.join("extracted.spice");
    // The script as Python wrote it, the paths' bytes as they are, which
    // `run_magic` refuses to write where they aren't UTF-8, as Python's
    // `write_text` did, so that no tool is given another path.
    let load = eda::load_top_cell(gds).map_err(|words| Failure::Raised(value_error(words)))?;
    let quoted = eda::tcl_string(netlist.as_os_str().as_bytes())
        .map_err(|words| Failure::Raised(value_error(words)))?;
    let script = [
        &load[..],
        b"\nextract all\next2spice lvs\next2spice -o ",
        &quoted[..],
        b"\n",
    ]
    .concat();
    let lines = eda::run_magic(
        &tools.magic,
        &tools.runfiles,
        &tools.pdk_root,
        &pdk.verification.magicrc,
        &script,
        workdir,
    )?;
    let cell = eda::loaded_cell(&lines, gds).map_err(Failure::Tool)?;
    if !netlist.exists() {
        return Err(Failure::Tool(ToolError(format!(
            "magic did not extract {}; see {}",
            eda::fs_str(gds.as_os_str()),
            eda::fs_str(workdir.join("magic.log").as_os_str())
        ))));
    }
    let text = eda::read_text(&netlist).map_err(Failure::Raised)?;
    let converted = in_netlist_units(&text, pdk).map_err(Failure::Raised)?;
    eda::write_text(&netlist, &converted).map_err(Failure::Raised)?;
    Ok((cell, netlist))
}

/// `text`'s lines as Python's `str.splitlines(keepends=True)` splits them:
/// each with its end, "\n", "\r", "\r\n", the vertical tab, the form feed,
/// the file, group and record separators, "\u{85}" or a line or paragraph
/// separator; the last without one where the text doesn't end with one.
fn lines_kept(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let end = match c {
            '\r' => match chars.peek() {
                Some((_, '\n')) => {
                    chars.next();
                    at + 2
                }
                _ => at + 1,
            },
            '\n' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}'
            | '\u{2029}' => at + c.len_utf8(),
            _ => continue,
        };
        lines.push(&text[start..end]);
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// `text`'s words as Python's `str.split()` parts them.
fn words(text: &str) -> Vec<&str> {
    text.split(python_format::is_space)
        .filter(|word| !word.is_empty())
        .collect()
}

/// The name and the value of `word`, one of a line's words, as the regular
/// expression `(\S+)=(\S+)` matches in it: the word to its last "=" that a
/// character follows, a character at least before it, and the rest; None
/// of a word that it doesn't match. Within a word, as `\S` matches no
/// space, and from its start, where a match anywhere in it starts.
fn parameter(word: &str) -> Option<(&str, &str)> {
    let (at, _) = word
        .char_indices()
        .rfind(|&(at, c)| c == '=' && at > 0 && at + 1 < word.len())?;
    Some((&word[..at], &word[at + 1..]))
}

/// Python's `str.lower`.
fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// The SI prefixes that Magic writes values with, by their letter, and
/// their scales (eda.py's `_PREFIXES`).
const PREFIXES: [(&str, f64); 6] = [
    ("a", 1e-18),
    ("f", 1e-15),
    ("p", 1e-12),
    ("n", 1e-9),
    ("u", 1e-6),
    ("m", 1e-3),
];

/// A value that Magic writes, a number with an SI prefix or none, its last
/// character's case folded, as eda.py's `_number` reads it: of Python's
/// `float`, which refuses, a ValueError.
fn magic_number(value: &str) -> Result<f64, Raised> {
    let last = value
        .chars()
        .next_back()
        .map_or(String::new(), |c| lower(&c.to_string()));
    let (body, scale) = match PREFIXES.iter().find(|(prefix, _)| *prefix == last) {
        Some(&(_, scale)) => {
            let cut = value.char_indices().next_back().map_or(0, |(at, _)| at);
            (&value[..cut], Some(scale))
        }
        None => (value, None),
    };
    let read = python_float::parse(body).ok_or_else(|| value_error(python_float::refusal(body)))?;
    Ok(scale.map_or(read, |scale| read * scale))
}

/// Python's true division of a float by an int, `value / by`: the
/// ZeroDivisionError of nought.
fn divided(value: f64, by: i64) -> Result<f64, Raised> {
    if by == 0 {
        return Err(Raised {
            class: "ZeroDivisionError",
            words: "float division by zero".to_string(),
        });
    }
    Ok(value / by as f64)
}

/// `spice`, a netlist that Magic extracted for LVS, which netgen reads and
/// no grammar of Ledare's does (`extract`), with each diode's area and
/// perimeter divided by what Magic multiplies them by beyond the netlists'
/// units (`DiodeSpice.extracted_area_factor` and
/// `extracted_perimeter_factor` in pdk.proto), as the schematic's netlists
/// write them and ngspice takes them (eda.py's `in_netlist_units`): a line
/// whose first word's first letter is a diode's card's, in Magic's
/// extraction, and whose last word but its parameters is such a diode's
/// cell, in any case.
pub fn in_netlist_units(spice: &str, pdk: &Pdk) -> Result<String, Raised> {
    let mut classes: HashMap<String, &DiodeSpice> = HashMap::new();
    for class in &pdk.diode_classes {
        if class.spice.extracted_area_factor > 1 || class.spice.extracted_perimeter_factor > 1 {
            classes.insert(lower(&class.cell), &class.spice);
        }
    }
    if classes.is_empty() {
        return Ok(spice.to_string());
    }
    let prefixes = circuit::devices::facts(circuit::devices::Kind::PdkDiode).extracted_prefixes;
    let mut written = String::with_capacity(spice.len());
    for line in lines_kept(spice) {
        let found = words(line);
        let cell = found
            .iter()
            .rev()
            .find(|word| !word.contains('='))
            .map_or(String::new(), |word| lower(word));
        let diode = found.first().is_some_and(|first| {
            let upper: String = first.chars().take(1).flat_map(char::to_uppercase).collect();
            prefixes.contains(upper.as_str())
        });
        match classes.get(&cell) {
            Some(given) if diode => written.push_str(&diode_line(line, given)?),
            _ => written.push_str(line),
        }
    }
    Ok(written)
}

/// A diode's `line` of an extracted netlist, with its area and its
/// perimeter in the netlists' units (`in_netlist_units`), each written as
/// Python's repr writes a float, its other words as they are; as it is
/// where it has no area or no perimeter. Each of its parameters is read
/// as a value that Magic writes (`magic_number`), the last of a name, in
/// any case.
fn diode_line(line: &str, spice: &DiodeSpice) -> Result<String, Raised> {
    let mut values: HashMap<String, f64> = HashMap::new();
    for word in words(line) {
        if let Some((name, value)) = parameter(word) {
            let read = magic_number(value)?;
            values.insert(lower(name), read);
        }
    }
    let (area_name, perimeter_name) = (lower(&spice.area), lower(&spice.perimeter));
    let (Some(&area), Some(&perimeter)) = (values.get(&area_name), values.get(&perimeter_name))
    else {
        return Ok(line.to_string());
    };
    let area = divided(area, spice.extracted_area_factor)?;
    let perimeter = divided(perimeter, spice.extracted_perimeter_factor)?;
    let mut found: HashMap<String, f64> = HashMap::new();
    found.insert(area_name, area);
    found.insert(perimeter_name, perimeter);
    // The line again, word by word, its spaces as they are.
    let mut written = String::with_capacity(line.len());
    let mut word_start: Option<usize> = None;
    let flush = |written: &mut String, word: &str| match parameter(word) {
        Some((name, _)) if found.contains_key(&lower(name)) => {
            let value = found[&lower(name)];
            written.push_str(&format!("{name}={}", python_format::float_repr(value)));
        }
        _ => written.push_str(word),
    };
    for (at, c) in line.char_indices() {
        if python_format::is_space(c) {
            if let Some(start) = word_start.take() {
                flush(&mut written, &line[start..at]);
            }
            written.push(c);
        } else if word_start.is_none() {
            word_start = Some(at);
        }
    }
    if let Some(start) = word_start {
        flush(&mut written, &line[start..]);
    }
    Ok(written)
}

/// The most digits of a number (external_spice.py's `_DIGITS`).
const DIGITS: usize = 21;

/// external_spice.py's `SpiceError`, which `number` raises.
const SPICE_ERROR: &str = "ledare.circuit.external_spice.SpiceError";

/// `chars` of one or more decimal digits, Unicode's as Python's `\d` reads
/// them, from `at`: where they end.
fn digits(chars: &[char], at: usize) -> usize {
    use signoff_items::Digits;
    let mut end = at;
    while end < chars.len() && signoff_items::Unicode.decimal(chars[end]).is_some() {
        end += 1;
    }
    end
}

/// `value`, a number of the grammar, as Ledare reads it: its digits and its
/// exponent as Python reads them, times the power of ten that its suffix
/// gives (external_spice.py's `number`, of the power nought): of what isn't
/// one, its SpiceError. The same reading as signoff/symmetry/cards.rs's,
/// until the external SPICE crate (step 11b) holds one for both.
fn number(value: &str) -> Result<f64, Raised> {
    let refused = || Raised {
        class: SPICE_ERROR,
        words: format!("{} isn't a number", python_format::repr(value)),
    };
    // `(\d+)(?:\.(\d+))?(?:e[+-]\d\d?)?(f|p|u)?`, the whole of it.
    let chars: Vec<char> = value.chars().collect();
    let whole = digits(&chars, 0);
    if whole == 0 {
        return Err(refused());
    }
    let mut at = whole;
    let mut fraction = 0;
    if chars.get(at) == Some(&'.') {
        let end = digits(&chars, at + 1);
        if end > at + 1 {
            fraction = end - at - 1;
            at = end;
        }
    }
    if chars.get(at) == Some(&'e') && matches!(chars.get(at + 1), Some('+' | '-')) {
        let end = digits(&chars, at + 2);
        // One or two digits, the exponent's.
        if end > at + 2 {
            at = (at + 2) + (end - at - 2).min(2);
        }
    }
    let suffix = match chars.get(at) {
        Some(c @ ('f' | 'p' | 'u')) => {
            at += 1;
            Some(*c)
        }
        _ => None,
    };
    if at != chars.len() || whole + fraction > DIGITS {
        return Err(refused());
    }
    let power = match suffix {
        None => 0,
        Some('u') => -6,
        Some('p') => -12,
        _ => -15,
    };
    // The mantissa, its digits as ASCII, as Python's `float` reads any
    // decimal digit.
    let mantissa: String = chars[..chars.len() - usize::from(suffix.is_some())]
        .iter()
        .map(|&c| {
            use signoff_items::Digits;
            match signoff_items::Unicode.decimal(c) {
                Some(digit) => char::from(b'0' + digit),
                None => c,
            }
        })
        .collect();
    let mantissa: f64 = mantissa.parse().map_err(|_| refused())?;
    // `float(f"1e{power}")`, the scale as Python reads it.
    let scale: f64 = format!("1e{power}").parse().map_err(|_| refused())?;
    Ok(mantissa * scale)
}

/// A length of a capacitor's, in nm, as Python's `round` gives an int of
/// a float: the float rounded half to even, which holds the int exactly;
/// -1 where the netlist's value isn't a number.
#[derive(Clone, Copy, Debug)]
struct Nm(f64);

impl PartialEq for Nm {
    fn eq(&self, other: &Nm) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for Nm {}

impl PartialOrd for Nm {
    fn partial_cmp(&self, other: &Nm) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Nm {
    fn cmp(&self, other: &Nm) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Python's `round` of a float to an int, half to even, as a float that
/// holds it exactly, its zero unsigned; the OverflowError and ValueError
/// of an infinity and a NaN, which have none.
fn rounded(value: f64) -> Result<f64, Raised> {
    if value.is_nan() {
        return Err(value_error(
            "cannot convert float NaN to integer".to_string(),
        ));
    }
    if value.is_infinite() {
        return Err(Raised {
            class: "OverflowError",
            words: "cannot convert float infinity to integer".to_string(),
        });
    }
    Ok(value.round_ties_even() + 0.0)
}

/// Where a capacitor of a subcircuit is: its class's cell, and the nets of
/// its terminals, a and b.
type Place = (String, Vec<String>);
/// A capacitor's width and length, in nm.
type Size = (Nm, Nm);
/// How many capacitors of each size, as a `Counter` counts them.
type Counts = BTreeMap<Size, BigInt>;

/// A length as a netlist in units of `unit_m` metres writes it, read as
/// ngspice reads a parameter (`number`), in nm; -1 where it isn't one,
/// which no capacitor's length is (mim_sizes.py's `_nm`).
fn nm(value: &str, unit_m: f64) -> Result<Nm, Raised> {
    match number(value) {
        Ok(read) => Ok(Nm(rounded(read * unit_m * 1e9)?)),
        Err(_) => Ok(Nm(-1.0)),
    }
}

/// A card's `m`, how many devices it stands for: 1 where it isn't a
/// number (mim_sizes.py's `_count`).
fn count(value: &str) -> Result<BigInt, Raised> {
    match number(value) {
        Ok(read) => Ok(whole(rounded(read)?)),
        Err(_) => Ok(BigInt::from(1)),
    }
}

/// The int that `value`, a float that holds one, is.
fn whole(value: f64) -> BigInt {
    use num_traits::FromPrimitive;
    BigInt::from_f64(value).unwrap_or_default()
}

/// The netlist's cards, each its words, its `+` lines joined, its comments
/// left out (mim_sizes.py's `_cards`).
fn cards(text: &str) -> Vec<Vec<&str>> {
    let mut found = Vec::new();
    let mut card: Vec<&str> = Vec::new();
    for line in python_format::splitlines(text) {
        let stripped = line.trim_matches(python_format::is_space);
        if stripped.is_empty() || stripped.starts_with('*') {
            continue;
        }
        if let Some(rest) = stripped.strip_prefix('+') {
            card.extend(words(rest));
            continue;
        }
        if !card.is_empty() {
            found.push(std::mem::take(&mut card));
        }
        card = words(stripped);
    }
    if !card.is_empty() {
        found.push(card);
    }
    found
}

/// The MIM capacitors of each subcircuit of the netlist `text`, by the
/// subcircuit's name, then by their class and their nets: X cards whose
/// cell is a capacitor class's, or the cell that Magic extracts it as,
/// their width and length read in the netlist's unit of length
/// (`Simulation.length_unit_m`), each counted as many times as its `m`
/// (mim_sizes.py's `_capacitors`). Neither Magic's netlists for LVS nor the
/// reference states an `.option scale`, which would change that unit. An X
/// card of no word but its parameters is Python's IndexError.
fn capacitors(text: &str, pdk: &Pdk) -> Result<BTreeMap<String, BTreeMap<Place, Counts>>, Raised> {
    let mut classes: HashMap<&str, &CapacitorClass> = HashMap::new();
    for class in &pdk.capacitor_classes {
        classes.insert(&class.cell, class);
        if !class.extracted_cell.is_empty() {
            classes.insert(&class.extracted_cell, class);
        }
    }
    let unit = pdk.simulation.length_unit_m;
    let mut found: BTreeMap<String, BTreeMap<Place, Counts>> = BTreeMap::new();
    let mut subckt = String::new();
    for words in cards(text) {
        let head = lower(words[0]);
        if head == ".subckt" && words.len() > 1 {
            subckt = words[1].to_string();
            found.entry(subckt.clone()).or_default();
        } else if head == ".ends" {
            subckt.clear();
        } else if head.starts_with('x') && !subckt.is_empty() {
            let positional: Vec<&str> =
                words.iter().copied().filter(|w| !w.contains('=')).collect();
            let Some(last) = positional.last() else {
                return Err(Raised {
                    class: "IndexError",
                    words: "list index out of range".to_string(),
                });
            };
            let Some(class) = classes.get(last) else {
                continue;
            };
            let mut given: HashMap<String, &str> = HashMap::new();
            for word in words.iter().filter(|w| w.contains('=')) {
                let (name, value) = word.split_once('=').unwrap_or((word, ""));
                given.insert(lower(name), value);
            }
            let read = |name: &str| given.get(&lower(name)).copied().unwrap_or("");
            let size = (
                nm(read(&class.spice.width), unit)?,
                nm(read(&class.spice.length), unit)?,
            );
            let nets = positional[1..positional.len().max(2) - 1]
                .iter()
                .map(|net| net.to_string())
                .collect();
            let m = count(given.get("m").copied().unwrap_or("1"))?;
            let place = (class.cell.clone(), nets);
            let counts = found
                .get_mut(&subckt)
                .expect("each subcircuit's entry")
                .entry(place)
                .or_default();
            *counts.entry(size).or_default() += m;
        }
    }
    Ok(found)
}

/// Whether `a` and `b` count alike, as Python's `Counter`s compare: a size
/// counted nought as one that isn't.
fn alike(a: Option<&Counts>, b: Option<&Counts>) -> bool {
    let counted = |counts: Option<&Counts>| -> Vec<(Size, BigInt)> {
        counts
            .into_iter()
            .flatten()
            .filter(|(_, n)| **n != BigInt::from(0))
            .map(|(size, n)| (*size, n.clone()))
            .collect()
    };
    counted(a) == counted(b)
}

/// `sizes` of class `cell`, each width by length in um and its count
/// (mim_sizes.py's `_described`).
fn described(cell: &str, sizes: Option<&Counts>) -> String {
    match sizes {
        Some(sizes) if !sizes.is_empty() => sizes
            .iter()
            .map(|((width, length), n)| {
                format!(
                    "{n} x {cell} {} by {} um",
                    python_format::format_g(width.0 / 1000.0),
                    python_format::format_g(length.0 / 1000.0)
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => "none".to_string(),
    }
}

/// `capacitors`, each on its nets (mim_sizes.py's `_listed`).
fn listed(capacitors: &BTreeMap<Place, Counts>) -> String {
    capacitors
        .iter()
        .map(|((cell, nets), sizes)| {
            format!("{} on {}", described(cell, Some(sizes)), nets.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// What differs between the MIM capacitors of `layout`, the netlist that
/// Magic extracted for LVS, and those of `reference`, the netlist that LVS
/// compares it with, in each subcircuit of the reference that has any:
/// each a line that names the subcircuit, the capacitors' nets and the
/// sizes that each netlist gives them there, or the subcircuit that Magic
/// didn't extract (mim_sizes.py's `unlike`).
pub fn unlike(layout: &str, reference: &str, pdk: &Pdk) -> Result<Vec<String>, Raised> {
    let found = capacitors(layout, pdk)?;
    let stated = capacitors(reference, pdk)?;
    let mut problems = Vec::new();
    for (subckt, wanted) in &stated {
        if wanted.is_empty() {
            continue;
        }
        let Some(drawn) = found.get(subckt) else {
            problems.push(format!(
                "{subckt}: its MIM capacitors, {} in the schematic, can't be compared: Magic \
                 extracted no cell of its name",
                listed(wanted)
            ));
            continue;
        };
        let mut places: Vec<&Place> = drawn.keys().chain(wanted.keys()).collect();
        places.sort();
        places.dedup();
        for place in places {
            let (here, there) = (drawn.get(place), wanted.get(place));
            if !alike(here, there) {
                let (cell, nets) = place;
                problems.push(format!(
                    "{subckt}: its MIM capacitors on {} are {} as extracted, but {} in the \
                     schematic",
                    nets.join(", "),
                    described(cell, here),
                    described(cell, there)
                ));
            }
        }
    }
    Ok(problems)
}
