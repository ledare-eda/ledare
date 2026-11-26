//! What the Rust program of a check that reads the electromigration check's
//! pool does of its action's files, as pool.py's `main` did for its Python
//! (proposals/layout_in_rust.md, step 16d): the crate
//! `signoff_pool_program`, of the voltage check's and the diode bias's
//! programs. Its `report` command (`Arguments`), with the PDK's descriptor
//! and sign-off file that its action gives, so that the program, which
//! every block's action of every PDK runs, carries none of them; the
//! electromigration limits
//! of the pool's programs' answers file (`limited`), and what a check's
//! error says of a declined column above the PDK's hottest (`uncovered`);
//! the check's own answers file, the readings and the circuit, each decoded
//! as protobuf's Python decoded it; and what it failed with, which the
//! program writes to stderr as `<class>: <words>`, the class by its
//! traceback's name, and exits 1, as ledare/signoff/programs.py reads it
//! (`fail`); a command line it can't read, its usage, and exits 2
//! (`refuse`).

use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, Message, MessageName};
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use pdk_rust_proto::ledare::Pdk;
use python_format::repr;
use python_os::{fs_words, pathlib};
use signoff_readings::{Class, Raised};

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
pub fn arguments(argv: &[OsString], signoff: bool) -> Result<Arguments, Usage> {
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
            b"--pool-answers" => {
                found.pool_answers = PathBuf::from(value);
                "--pool-answers"
            }
            b"--answers" => {
                found.answers = PathBuf::from(value);
                "--answers"
            }
            b"--report" => {
                found.report = PathBuf::from(value);
                "--report"
            }
            b"--descriptor" => {
                found.descriptor = PathBuf::from(value);
                "--descriptor"
            }
            b"--signoff" if signoff => {
                found.signoff = Some(PathBuf::from(value));
                "--signoff"
            }
            b"--pool-error" => {
                found.pool_error = Some(PathBuf::from(value));
                "--pool-error"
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
    let required: &[&str] = if signoff {
        &[
            "--block",
            "--circuit",
            "--pdk",
            "--descriptor",
            "--signoff",
            "--readings",
            "--pool-answers",
            "--answers",
            "--report",
        ]
    } else {
        &[
            "--block",
            "--circuit",
            "--pdk",
            "--descriptor",
            "--readings",
            "--pool-answers",
            "--answers",
            "--report",
        ]
    };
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
    Ok(found)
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
/// (`--pdk`), else the FileNotFoundError of pdk.py's `load`, which found no
/// descriptor of that name.
pub fn descriptor(given: &Arguments) -> Result<Pdk, Raised> {
    let found: Pdk = message(&given.descriptor)?;
    if found.name != given.pdk {
        return Err(Raised::new(
            Class::Os("FileNotFoundError"),
            format!(
                "_main/ledare/pdk/{}.binpb is not in the runfiles; is the PDK a dependency?",
                given.pdk
            ),
        ));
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
/// (-?[\d.]+) °C", the first that does, its number's text.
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
            .take_while(|c| !c.is_whitespace())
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
                .take_while(|&(k, c)| c.is_ascii_digit() || c == '.' || (k == 0 && c == '-'))
                .map(|(_, c)| c.len_utf8())
                .sum::<usize>();
            let mut lengths: Vec<usize> = (1..=number_len).collect();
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

/// `float(text)` of digits, points and a leading minus: None where Python
/// refuses it ("1.2.3", ".").
fn python_float(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.matches('.').count() > 1 || !digits.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse::<f64>().ok()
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

/// What the program failed with, `raised`, written to stderr as the last
/// line of Python's traceback gives it, `<class>: <words>` and a newline,
/// as the sign-off program writes its own, for programs.py's helper to
/// raise again; the program then exits 1.
pub fn fail(raised: &Raised) -> ! {
    // A KeyError's words are its key's repr, as Python's str() of it gives
    // them; the crates' KeyError holds the key itself, a str.
    let words = match raised.class {
        Class::KeyError => repr(&raised.words),
        _ => raised.words.clone(),
    };
    eprintln!("{}: {words}", raised.class.traceback());
    std::process::exit(1);
}

/// A command line that isn't the `report` command's: printed, as argparse
/// prints it, of a program that reads the sign-off file where `signoff`,
/// and the program exits 2.
pub fn refuse(program: &str, signoff: bool, usage: &Usage) -> ! {
    let signoff = if signoff { " --signoff SIGNOFF" } else { "" };
    eprintln!(
        "usage: {program} report --block BLOCK --circuit CIRCUIT --pdk PDK --descriptor DESCRIPTOR\
         {signoff} --readings READINGS --pool-answers POOL_ANSWERS --answers ANSWERS \
         --report REPORT [--pool-part {{given,deferred}}] [--pool-error POOL_ERROR]"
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
