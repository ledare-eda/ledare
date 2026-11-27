//! What the Rust program of a check that reads the electromigration check's
//! pool does of its action's files, as pool.py's `main` did for its Python
//! (proposals/layout_in_rust.md, step 16d): the crate
//! `signoff_pool_program`, of the voltage check's, the diode bias's and the
//! resistor currents' programs. Its `report` command (`Arguments`), with
//! the PDK's descriptor
//! and sign-off file that its action gives, so that the program, which
//! every block's action of every PDK runs, carries none of them; the
//! electromigration limits
//! of the pool's programs' answers file (`limited`), and what a check's
//! error says of a declined column above the PDK's hottest (`uncovered`);
//! the check's own answers file, the readings and the circuit, each decoded
//! as protobuf's Python decoded it; the pool's part where the check reads
//! it, of the readings or apart, as a sweep read it in process (`pool`);
//! a check's fills' records that a sweep couldn't make (`unrecorded`);
//! that the program runs for a sweep (`--in-process`); and what it failed
//! with, which the
//! program writes to stderr as `<class>: <words>`, the class by its
//! traceback's name, and exits 1, as ledare/signoff/programs.py reads it
//! (`fail`); a command line it can't read, its usage, and exits 2
//! (`refuse`).

use std::borrow::Cow;
use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, Message, MessageName};
use cell_tree::{Refusal, Tree};
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use pdk_rust_proto::ledare::Pdk;
use python_format::repr;
use python_os::{fs_words, pathlib};
use readings_rust_proto::ledare::PoolReadings;
use signoff_readings::{Class, PoolPart, Raised};

/// The `report` command's arguments, of the check's action: the target, as
/// errors name it; the circuit that the layout action drew; the block's
/// process and its descriptor; the check's readings; the PDK's answers
/// file of the pool's programs and the check's own set's; where the report
/// goes; and the PDK's sign-off file, of a check that reads its answer to
/// the hazard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    pub block: String,
    pub circuit: PathBuf,
    pub pdk: String,
    pub readings: PathBuf,
    pub pool_answers: PathBuf,
    pub answers: PathBuf,
    pub cells: PathBuf,
    pub report: PathBuf,
    pub descriptor: PathBuf,
    pub signoff: Option<PathBuf>,
    /// That the readings hold no pool's part, which the program asks for
    /// where the check reads it (`--pool-part=deferred`, `defer`).
    pub deferred: bool,
    /// The file of the words of what reading the pool in process raised
    /// that the check reports, empty or not, where it reads the pool
    /// (`--pool-error`, `refused`), as programs.py's caller gives it.
    pub pool_error: Option<PathBuf>,
    /// The file of the pool's part, read in process, apart from the
    /// readings, whose own it stands for whole where the check reads the
    /// pool (`--pool`, `pool`), as programs.py's caller gives it.
    pub pool: Option<PathBuf>,
    /// That the channels' part is apart and not given, which the program
    /// asks for where its check reads it (`--channels-part=deferred`).
    pub channels_deferred: bool,
    /// The file of the channels read in process (`--channels`).
    pub channels: Option<PathBuf>,
    /// The file of the words of what reading them in process raised that
    /// the check reports (`--channels-error`).
    pub channels_error: Option<PathBuf>,
    /// Each fill whose record a sweep couldn't make in process, of the
    /// check's answers (`--unrecorded`, once for each), and of those whose
    /// error the check reports where it asks for the record, the file of
    /// its words (`--unrecorded-error=<k>:<path>`): where the check asks
    /// for that record, the program reports them, or exits `DEFERRED`,
    /// naming the fill, for its caller to raise what making it raised
    /// (`unrecorded`).
    pub unrecorded: Vec<usize>,
    pub unrecorded_error: Vec<(usize, PathBuf)>,
    /// That the program runs for a sweep or a test, of readings built in
    /// process (`--in-process`, a flag), whose report is the check's
    /// Python's `measure`'s: its error as the check gave it, never naming a
    /// declined column, which only the action's did (`uncovered`).
    pub in_process: bool,
}

/// What a program's `report` command takes beside what every one does: the
/// PDK's sign-off file (`--signoff`), the answers file of its check's set
/// (`--answers`), and the cells that the layout action drew (`--cells`),
/// each required where it takes it and refused where it doesn't, as
/// pool.py's `report` command asked for its own; and, of a check that
/// reads a pool of its own beside the electromigration check's, the hot
/// carriers' of channels (`channels`), that pool's part apart where a sweep
/// read it in process (`--channels-part`, `--channels`,
/// `--channels-error`), as the pool's own (`pool`); and, of a check whose
/// own answers file holds its fills' records, which a sweep makes in
/// process, each that it couldn't make (`records`, `--unrecorded`,
/// `--unrecorded-error`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Takes {
    pub signoff: bool,
    pub answers: bool,
    pub cells: bool,
    pub channels: bool,
    pub records: bool,
    /// That the check's own answers hold the electromigration limits, the
    /// electromigration check's, which takes no answers of the pool's
    /// programs (`--pool-answers`).
    pub limits: bool,
}

/// Why a command line isn't the `report` command's, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage(pub String);

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The arguments of `argv`, the program's own after its name, as the
/// system gives them: `report`, then each option as `--name=value` or
/// `--name value`, each of the action's required, as pool.py's `report`
/// command requires them, and `--signoff` where `signoff` (the diode
/// bias's). A path is any bytes, as argparse took them; the target, the
/// PDK and `--pool-part` are words, and a command line that gives them of
/// bytes that aren't UTF-8 is refused, which argparse took (a departure:
/// no action gives one).
pub fn arguments(argv: &[OsString], takes: Takes) -> Result<Arguments, Usage> {
    let mut given = argv.iter();
    match given.next().map(|a| a.to_str()) {
        Some(Some("report")) => {}
        Some(other) => {
            return Err(Usage(format!(
                "no command {}; the command is report",
                repr(other.unwrap_or("\u{fffd}"))
            )));
        }
        None => return Err(Usage("the command is report".to_string())),
    }
    let mut found = Arguments::default();
    let mut seen: Vec<&'static str> = Vec::new();
    while let Some(argument) = given.next() {
        let bytes = argument.as_bytes();
        if bytes == b"--in-process" {
            found.in_process = true;
            continue;
        }
        let (name, value): (&[u8], OsString) = match bytes.iter().position(|&b| b == b'=') {
            Some(at) => (&bytes[..at], OsString::from_vec(bytes[at + 1..].to_vec())),
            None => {
                let value = given
                    .next()
                    .ok_or_else(|| Usage(format!("{} takes a value", fs_words(bytes))))?;
                (bytes, value.clone())
            }
        };
        let words = |option: &str| -> Result<String, Usage> {
            value
                .to_str()
                .map(str::to_string)
                .ok_or_else(|| Usage(format!("argument {option}: not UTF-8")))
        };
        let field: &'static str = match name {
            b"--block" => {
                found.block = words("--block")?;
                "--block"
            }
            b"--circuit" => {
                found.circuit = PathBuf::from(value);
                "--circuit"
            }
            b"--pdk" => {
                found.pdk = words("--pdk")?;
                "--pdk"
            }
            b"--readings" => {
                found.readings = PathBuf::from(value);
                "--readings"
            }
            b"--pool-answers" if !takes.limits => {
                found.pool_answers = PathBuf::from(value);
                "--pool-answers"
            }
            b"--answers" if takes.answers => {
                found.answers = PathBuf::from(value);
                "--answers"
            }
            b"--cells" if takes.cells => {
                found.cells = PathBuf::from(value);
                "--cells"
            }
            b"--report" => {
                found.report = PathBuf::from(value);
                "--report"
            }
            b"--descriptor" => {
                found.descriptor = PathBuf::from(value);
                "--descriptor"
            }
            b"--signoff" if takes.signoff => {
                found.signoff = Some(PathBuf::from(value));
                "--signoff"
            }
            b"--pool-error" => {
                found.pool_error = Some(PathBuf::from(value));
                "--pool-error"
            }
            b"--channels-part" if takes.channels => {
                found.channels_deferred = match words("--channels-part")?.as_str() {
                    "given" => false,
                    "deferred" => true,
                    other => {
                        return Err(Usage(format!(
                            "argument --channels-part: invalid choice: {} (choose from 'given', \
                             'deferred')",
                            repr(other)
                        )));
                    }
                };
                "--channels-part"
            }
            b"--channels" if takes.channels => {
                found.channels = Some(PathBuf::from(value));
                "--channels"
            }
            b"--channels-error" if takes.channels => {
                found.channels_error = Some(PathBuf::from(value));
                "--channels-error"
            }
            b"--unrecorded" if takes.records => {
                let words = words("--unrecorded")?;
                found.unrecorded.push(words.parse().map_err(|_| {
                    Usage(format!(
                        "argument --unrecorded: invalid int value: {}",
                        repr(&words)
                    ))
                })?);
                "--unrecorded"
            }
            b"--unrecorded-error" if takes.records => {
                // `<k>:<path>`: the fill, of digits, then its file, any
                // bytes.
                let bytes = value.as_bytes();
                let at = bytes.iter().position(|&b| b == b':');
                let k = at
                    .and_then(|at| std::str::from_utf8(&bytes[..at]).ok())
                    .and_then(|k| k.parse::<usize>().ok());
                let (Some(at), Some(k)) = (at, k) else {
                    return Err(Usage(format!(
                        "argument --unrecorded-error: not <fill>:<path>: {}",
                        fs_words(bytes)
                    )));
                };
                found.unrecorded_error.push((
                    k,
                    PathBuf::from(OsString::from_vec(bytes[at + 1..].to_vec())),
                ));
                "--unrecorded-error"
            }
            b"--pool" => {
                found.pool = Some(PathBuf::from(value));
                "--pool"
            }
            b"--pool-part" => {
                found.deferred = match words("--pool-part")?.as_str() {
                    "given" => false,
                    "deferred" => true,
                    other => {
                        return Err(Usage(format!(
                            "argument --pool-part: invalid choice: {} (choose from 'given', \
                             'deferred')",
                            repr(other)
                        )));
                    }
                };
                "--pool-part"
            }
            other => {
                return Err(Usage(format!("unrecognized argument: {}", fs_words(other))));
            }
        };
        seen.push(field);
    }
    let mut required = vec!["--block"];
    if takes.cells {
        required.push("--cells");
    }
    required.extend(["--circuit", "--pdk", "--descriptor"]);
    if takes.signoff {
        required.push("--signoff");
    }
    required.push("--readings");
    if !takes.limits {
        required.push("--pool-answers");
    }
    if takes.answers {
        required.push("--answers");
    }
    required.push("--report");
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|name| !seen.contains(name))
        .collect();
    if !missing.is_empty() {
        return Err(Usage(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    if found.deferred && found.pool.is_some() {
        return Err(Usage(
            "argument --pool: not allowed with argument --pool-part=deferred".to_string(),
        ));
    }
    if let Some((k, _)) = found
        .unrecorded_error
        .iter()
        .find(|(k, _)| !found.unrecorded.contains(k))
    {
        return Err(Usage(format!(
            "argument --unrecorded-error: not allowed without argument --unrecorded={k}"
        )));
    }
    if found.channels_deferred && found.channels.is_some() {
        return Err(Usage(
            "argument --channels: not allowed with argument --channels-part=deferred".to_string(),
        ));
    }
    Ok(found)
}

/// The error of a library that the tree refused, as `Library.FromString`
/// or `from_library` raised it.
pub fn refused_cells(refusal: Refusal) -> Raised {
    let class = match refusal.kind() {
        "DecodeError" => Class::DecodeError,
        "CellError" => Class::CellError,
        "RecursionError" => Class::RecursionError,
        _ => Class::ValueError,
    };
    Raised::new(class, refusal.to_string())
}

/// The cells that the block's layout action drew of `package`, its
/// circuit, as pool.py's `_cells` read them: a ValueError of the cells of
/// another top.
pub fn cells(given: &Arguments, package: &Package) -> Result<Tree, Raised> {
    let bytes = read(&given.cells)?;
    let library = Tree::decoded(&bytes).map_err(refused_cells)?;
    if library.top != package.top {
        return Err(Raised::new(
            Class::ValueError,
            format!(
                "{} has the cells of {}, not of {}",
                fs_words(given.cells.as_os_str().as_bytes()),
                library.top,
                package.top
            ),
        ));
    }
    Tree::of(library, bytes).map_err(refused_cells)
}

/// `bytes` decoded as `M`, as protobuf's Python decodes it, its repeated
/// fields as long as a block's: protobuf's DecodeError where they don't
/// decode, in upb's words, which name the message's type.
pub fn decoded<M: Message + MessageName>(bytes: &[u8]) -> Result<M, Raised> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|_| {
            Raised::new(
                Class::DecodeError,
                format!("Error parsing message with type '{}'", M::FULL_NAME),
            )
        })
}

/// The system's error of the file at `path`, in Python's class and words
/// (python_os.rs's `os_error`).
fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    let (class, words) = python_os::os_error(error, path);
    Raised::new(Class::Os(class), words)
}

/// The bytes of the file at `path`, as `Path(path).read_bytes()` read them.
pub fn read(path: &Path) -> Result<Vec<u8>, Raised> {
    let path = pathlib(path.as_os_str());
    std::fs::read(&path).map_err(|e| os_error(&e, &path))
}

/// The file at `path`, decoded as `M`.
pub fn message<M: Message + MessageName>(path: &Path) -> Result<M, Raised> {
    decoded(&read(path)?)
}

/// The PDK's descriptor of `given`, compiled from ledare/pdk/<name>.txtpb,
/// as its action gives it (`--descriptor`): of the PDK that it names
/// (`--pdk`), else, of a descriptor of another PDK or none at all, the
/// FileNotFoundError of pdk.py's `load`, which found no descriptor of that
/// name.
pub fn descriptor(given: &Arguments) -> Result<Pdk, Raised> {
    // The FileNotFoundError that pdk.py's `load` raised of the PDK's
    // runfile, where the descriptor isn't there or isn't the PDK's.
    let unknown = || {
        Raised::new(
            Class::Os("FileNotFoundError"),
            format!(
                "_main/ledare/pdk/{}.binpb is not in the runfiles; is the PDK a dependency?",
                given.pdk
            ),
        )
    };
    let found: Pdk = match message(&given.descriptor) {
        Err(raised) if raised.class == Class::Os("FileNotFoundError") => return Err(unknown()),
        read => read?,
    };
    if found.name != given.pdk {
        return Err(unknown());
    }
    Ok(found)
}

/// A PDK with its electromigration limits of the pool's programs' answers
/// file, and of each estimate of a column above the PDK's hottest that the
/// block declines, the temperatures of its columns, which then cover no use
/// (electromigration/limits.py's `Limits`).
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub pdk: Pdk,
    pub declined: Vec<(String, Vec<f64>)>,
}

/// The columns above the PDK's hottest that `taken`, an answers file,
/// keeps, as descriptor_answers.py's `of` reads them: each taken one's
/// derating, then each declined one's uncovered temperatures, by its name,
/// a later one of a name in an earlier one's place; a QuantityError where a
/// quantity isn't in its unit.
pub fn columns(taken: &DescriptorAnswers) -> Result<Vec<(String, Vec<f64>)>, Raised> {
    let quantity = |q: Option<&quantity_rust_proto::ledare::Quantity>, unit: &str| {
        quantity::value_in(&q.cloned().unwrap_or_default(), unit)
            .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))
    };
    for column in taken.planned.iter().filter(|c| !c.declined) {
        quantity(column.derating.as_option(), "1")?;
    }
    let mut declined: Vec<(String, Vec<f64>)> = Vec::new();
    for column in taken.planned.iter().filter(|c| c.declined) {
        let temperatures = column
            .uncovered
            .iter()
            .map(|t| quantity(Some(t), "degC"))
            .collect::<Result<Vec<f64>, Raised>>()?;
        match declined
            .iter_mut()
            .find(|(name, _)| *name == column.estimate)
        {
            Some(found) => found.1 = temperatures,
            None => declined.push((column.estimate.clone(), temperatures)),
        }
    }
    Ok(declined)
}

/// `pdk` with the electromigration limits of `taken`, the pool's programs'
/// answers file (limits.py's `limited`), and its declined columns
/// (`columns`).
pub fn limited(mut pdk: Pdk, taken: &DescriptorAnswers) -> Result<Limits, Raised> {
    let declined = columns(taken)?;
    let electromigration = taken
        .answers
        .as_option()
        .and_then(|a| a.electromigration.as_option())
        .cloned()
        .unwrap_or_default();
    pdk.signoff.get_or_insert_default().electromigration =
        buffa::MessageField::some(electromigration);
    Ok(Limits { pdk, declined })
}

/// `error`, a check's, with each column above the PDK's hottest that the
/// block declines named, where the error is that no limits cover the use's
/// temperature, as a Tech's error says it, and the declined column would
/// have covered it (limits.py's `uncovered`); `error` as it is otherwise.
/// Raises Python's ValueError of a temperature that `float` refuses.
pub fn uncovered(error: &str, limits: &Limits) -> Result<String, Raised> {
    let Some(number) = uncovered_celsius(error) else {
        return Ok(error.to_string());
    };
    let celsius = python_float(number).ok_or_else(|| {
        Raised::new(
            Class::ValueError,
            format!("could not convert string to float: {}", repr(number)),
        )
    })?;
    let mut names: Vec<&str> = limits
        .declined
        .iter()
        .filter(|(_, temperatures)| temperatures.iter().any(|&t| celsius <= t))
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort();
    if names.is_empty() {
        return Ok(error.to_string());
    }
    Ok(format!(
        "{error}; the target declines {}, Ledare's estimate of the limits above the PDK's \
         hottest, which would cover it",
        names.join(", ")
    ))
}

/// The temperature in `error` where it says that no source covers a PDK
/// at it, as limits.py's `_UNCOVERED` finds it, "no source covers \S+ at
/// (-?[\d.]+) °C", the first that does, its number's text: `\S` any
/// character that `str.isspace` counts no space, `\d` any of Unicode's
/// decimal digits, as Python's `re` reads them of a str.
fn uncovered_celsius(error: &str) -> Option<&str> {
    const LEAD: &str = "no source covers ";
    let mut from = 0;
    while let Some(at) = error[from..].find(LEAD) {
        let start = from + at + LEAD.len();
        from = start;
        let rest = &error[start..];
        // \S+: one or more characters that aren't whitespace, as long as it
        // can, then back as the rest needs it.
        let word_len: usize = rest
            .chars()
            .take_while(|&c| !python_format::is_space(c))
            .map(char::len_utf8)
            .sum();
        if word_len == 0 {
            continue;
        }
        let mut ends: Vec<usize> = rest[..word_len]
            .char_indices()
            .map(|(k, c)| k + c.len_utf8())
            .collect();
        ends.reverse();
        for end in ends {
            let tail = &rest[end..];
            let Some(tail) = tail.strip_prefix(" at ") else {
                continue;
            };
            let number_len = tail
                .char_indices()
                .take_while(|&(k, c)| decimal(c).is_some() || c == '.' || (k == 0 && c == '-'))
                .map(|(_, c)| c.len_utf8())
                .sum::<usize>();
            // `[\d.]+` backs off a character at a time, so each length ends
            // at a character's end: a digit of several bytes is never cut.
            let mut lengths: Vec<usize> = tail[..number_len]
                .char_indices()
                .map(|(k, c)| k + c.len_utf8())
                .collect();
            lengths.reverse();
            for length in lengths {
                let number = &tail[..length];
                if number == "-" || !tail[length..].starts_with(" °C") {
                    continue;
                }
                return Some(number);
            }
        }
    }
    None
}

/// The value of `c` where it is one of Unicode's decimal digits, which
/// Python's `\d` and `float` read.
fn decimal(c: char) -> Option<u8> {
    use signoff_items::Digits;
    signoff_items::Unicode.decimal(c)
}

/// `float(text)` of decimal digits, points and a leading minus, each digit
/// read as its ASCII one, as Python's `float` reads Unicode's: None where
/// Python refuses it ("1.2.3", ".").
fn python_float(text: &str) -> Option<f64> {
    let ascii: String = text
        .chars()
        .map(|c| decimal(c).map_or(c, |d| char::from(b'0' + d)))
        .collect();
    let digits = ascii.strip_prefix('-').unwrap_or(&ascii);
    if digits.matches('.').count() > 1 || !digits.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    ascii.parse::<f64>().ok()
}

/// The exit status of a program whose readings hold no pool's part
/// (`--pool-part=deferred`) where its check reads it: program.py's caller
/// then reads the pool and runs it again with the readings whole
/// (ledare/signoff/pool_program.py), so that a check that reads no pool, as
/// the diode bias of a block without a diode, never has it read, as the
/// Python read it only there.
pub const DEFERRED: i32 = 3;

/// Where the check reads the pool, of readings without its part: the
/// program exits `DEFERRED`, having written nothing.
pub fn defer() -> ! {
    std::process::exit(DEFERRED);
}

/// What reading the pool in process raised that the check reports, of
/// `given`, which the check reports where it reads the pool: the words of
/// the file of `--pool-error`, empty or not; None of a command line without
/// one.
pub fn refused(given: &Arguments) -> Result<Option<String>, Raised> {
    match &given.pool_error {
        None => Ok(None),
        Some(path) => Ok(Some(String::from_utf8_lossy(&read(path)?).into_owned())),
    }
}

/// The pool's part as a check reads it where it reads the pool, which a
/// program reads there and nowhere else (`pool`).
// Made once a run, where the check reads the pool, and moved once: its
// size costs nothing.
#[allow(clippy::large_enum_variant)]
pub enum Pooled<'r> {
    /// What reading it in process raised that the check reports, its
    /// words, of `--pool-error`.
    Refused(String),
    /// The part, and the message that holds its periods' waveforms, which
    /// the check fetches of it.
    Read(PoolPart, Cow<'r, PoolReadings>),
}

/// The pool's part of `given`, whose readings are `readings`, where its
/// check reads it: of readings without it (`--pool-part=deferred`), the
/// program exits `DEFERRED`; else the words of what reading it in process
/// raised that the check reports (`--pool-error`); else the part read in
/// process (`--pool`), whose own fields stand for the readings' whole, its
/// `read` unasked, as readings.py's `_pool_part` took a part of `_pool`;
/// else the readings' own, a file's. Each file is read here, as the
/// Python read the pool only where its check read it.
pub fn pool<'r>(given: &Arguments, readings: &'r PoolReadings) -> Result<Pooled<'r>, Raised> {
    if given.deferred {
        defer();
    }
    if let Some(words) = refused(given)? {
        return Ok(Pooled::Refused(words));
    }
    let Some(path) = &given.pool else {
        return Ok(Pooled::Read(
            PoolPart::of(readings),
            Cow::Borrowed(readings),
        ));
    };
    let part: PoolReadings = message(path)?;
    let mut found = PoolPart::of(&part);
    found.file = false;
    Ok(Pooled::Read(found, Cow::Owned(part)))
}

/// A check's own pool's part as it reads it, of the channels (`channels`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// In the readings' file, as the readings action wrote it.
    InFile,
    /// What reading it in process raised that the check reports, its
    /// words.
    Refused(String),
    /// Read in process, in the file at this path.
    Given(PathBuf),
}

/// The channels' part of `given` where its check reads it: of a part apart
/// and not given (`--channels-part=deferred`), the program exits
/// `DEFERRED`; else the words of what reading it in process raised that
/// the check reports (`--channels-error`), its file (`--channels`), or the
/// readings' own. Each file is read where the check reads the part, as the
/// Python read it there.
pub fn channels(given: &Arguments) -> Result<Part, Raised> {
    if given.channels_deferred {
        defer();
    }
    if let Some(path) = &given.channels_error {
        return Ok(Part::Refused(
            String::from_utf8_lossy(&read(path)?).into_owned(),
        ));
    }
    Ok(match &given.channels {
        Some(path) => Part::Given(path.clone()),
        None => Part::InFile,
    })
}

/// The line that the program writes to stderr where its check asks for a
/// record that a sweep couldn't make, of `k`, its fill, before it exits
/// `DEFERRED` (`unrecorded`), which pool_program.py reads.
pub fn unrecorded_line(k: usize) -> String {
    format!("unrecorded fill {k}")
}

/// Of the check's answers, whose `k`th fill's record it asks for: None
/// where the answers file holds it; else, of a fill whose record a sweep
/// couldn't make in process (`--unrecorded`), the words of what making it
/// raised that the check reports there (`--unrecorded-error`), or, of
/// what it raised else, the program writes the fill (`unrecorded_line`)
/// and exits `DEFERRED`, having written nothing, for pool_program.py to
/// raise it, as the Python raised it where its check made that record and
/// nowhere else.
pub fn unrecorded(given: &Arguments, k: usize) -> Result<Option<String>, Raised> {
    if !given.unrecorded.contains(&k) {
        return Ok(None);
    }
    match given.unrecorded_error.iter().find(|(fill, _)| *fill == k) {
        Some((_, path)) => Ok(Some(String::from_utf8_lossy(&read(path)?).into_owned())),
        None => {
            eprintln!("{}", unrecorded_line(k));
            defer()
        }
    }
}

/// What the program failed with, `raised`, written to stderr as the last
/// line of Python's traceback gives it, `<class>: <words>` and a newline,
/// as the sign-off program writes its own, for programs.py's helper to
/// raise again; the program then exits 1.
pub fn fail(raised: &Raised) -> ! {
    eprintln!("{}", failed(raised));
    std::process::exit(1);
}

/// The line that `fail` writes of `raised`, without its newline: a bare
/// StopIteration, which the Python raised of no words and no args, as its
/// traceback writes it, its class alone, which programs.py raises again
/// bare.
pub fn failed(raised: &Raised) -> String {
    // A KeyError's words are its key's repr, as Python's str() of it gives
    // them; the crates' KeyError holds the key itself, a str.
    let words = match raised.class {
        Class::KeyError => repr(&raised.words),
        Class::StopIteration if raised.words.is_empty() => return raised.class.traceback(),
        _ => raised.words.clone(),
    };
    format!("{}: {words}", raised.class.traceback())
}

/// A command line that isn't the `report` command's: printed, as argparse
/// prints it, of a program that takes what `takes` says, and the program
/// exits 2.
pub fn refuse(program: &str, takes: Takes, usage: &Usage) -> ! {
    let cells = if takes.cells { " --cells CELLS" } else { "" };
    let signoff = if takes.signoff {
        " --signoff SIGNOFF"
    } else {
        ""
    };
    let answers = if takes.answers {
        " --answers ANSWERS"
    } else {
        ""
    };
    let channels = if takes.channels {
        " [--channels-part {given,deferred}] [--channels CHANNELS] [--channels-error \
         CHANNELS_ERROR]"
    } else {
        ""
    };
    let records = if takes.records {
        " [--unrecorded UNRECORDED] [--unrecorded-error UNRECORDED_ERROR]"
    } else {
        ""
    };
    let pool_answers = if takes.limits {
        ""
    } else {
        " --pool-answers POOL_ANSWERS"
    };
    eprintln!(
        "usage: {program} report --block BLOCK{cells} --circuit CIRCUIT --pdk PDK \
         --descriptor DESCRIPTOR{signoff} --readings READINGS{pool_answers}{answers} --report \
         REPORT [--pool-part {{given,deferred}}] [--pool POOL] \
         [--pool-error POOL_ERROR]{channels}{records} [--in-process]"
    );
    eprintln!("{program}: error: {usage}");
    std::process::exit(2);
}

/// The report's bytes, written to `path`, as `Path(path).write_bytes()`
/// wrote them.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), Raised> {
    let path = pathlib(path.as_os_str());
    std::fs::write(&path, bytes).map_err(|e| os_error(&e, &path))
}

#[cfg(test)]
#[path = "pool_program_tests.rs"]
mod tests;
