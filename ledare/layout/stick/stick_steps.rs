//! `stick_steps`, the program of a stick diagram's declarations and
//! expansion steps, which the build's actions run in the place of
//! stick_layout.py's since step 8c-2 of proposals/layout_in_rust.md: on the
//! same command line, it runs Stick's front end (`stick_declarations`) or its
//! expansion (`stick_expand`) as diagram.py's `declarations` and `expand`
//! ran them, so that it writes what they wrote, and fails where
//! stick_layout failed, in its words:
//!
//!     stick_steps declarations COMMON --stick-declarations=<program>
//!         --output=<declarations.binpb> --statements=<statements.binpb>
//!         [--subcell-depth=<the block's subcell_depth, 1 by default>]
//!         [--subcells=<directory> --parts=<directory> --source=<directory>]
//!     stick_steps expand COMMON --stick-expand=<program> --rows=<rows.binpb>
//!         --output=<expanded.binpb> --text=<expanded.txt>
//!         [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]
//!
//! COMMON is what every step reads of the diagram and the variant:
//!
//!     --block=<label> --variant=<name> --pdk=<pdk>
//!     --diagram=<block>.stk --descriptors=<the protos of the block's code>
//!     --pdks=<the block's PDKs> --pdk-descriptors=<pdk.proto's descriptors>
//!     --parameters-text=<the built parameters> --parameters=<in binary>
//!     --circuit-in=<the schematic's circuit> --images=<its nets' images>
//!     --pdk-descriptor=<the PDK's descriptor, binary>
//!
//! The command line is read as `argparse` read it for stick_layout's
//! parser (stick_arguments.rs), then refused as stick_layout's `run` refused it,
//! in its order (`steps`): `draw`, which the drawing program draws; a
//! subcell's flags that no step takes together; a script; the diagram's
//! flags missing; children's cells; a part of the front end's. Then each
//! file is read as `run` read it (stick_failures.rs): the part, the
//! diagram, a directory's derived source, the parameters' header.
//!
//! Stick's program is run on diagram.py's line (`_run`), each path as
//! `pathlib` writes it, its output read as `subprocess.run(text=True)`
//! read it, UTF-8 with its newlines made `\n`: where it refuses the diagram,
//! exit 1, its diagnostics, its stdout, are the step's refusal, after the
//! block and its stage (`DiagramError`), and else, but exit 0, an error of
//! Ledare's, with its stderr (a RuntimeError). The front end given the
//! subcells' directories writes each subcell's files, and the parts that
//! the block's own layout calls are copied apart (`called_parts`); the
//! expansion's stdout, the cells' pins that no symmetry gives an image, is
//! printed.
//!
//! A refusal is printed after stick_layout's banner (`banner`), exit 1; a
//! `SystemExit`'s words alone, exit 1; an error that the Python didn't
//! catch, which ended it in a traceback, as the input that failed, the
//! error's class and its words, after `stick_steps: `, exit 1; a command
//! line that `argparse` refused after its usage, exit 2.

use part_rust_proto::ledare::stick::Part;
use python_format::is_space;
use python_text::{code_points, decimal, decode_error, path as python_path, printed, printed_os};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use stick_arguments::Arguments;
use stick_failures::{Failure, banner, decoded, diagram_of, header, os_unread, raised};

#[cfg(test)]
#[path = "stick_steps_tests.rs"]
mod tests;

/// The step that `argv` names run in the process's environment, its words
/// written to `out` and `err` as stick_layout wrote them: its exit status.
pub fn run(argv: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    run_with(argv, &|name| std::env::var_os(name), out, err)
}

/// The step that `argv` names run in the environment `env`: what CPython
/// refuses to start of first (`python_text::startup_refusal`); then the
/// command line read under its limit of an int's digits; then the step; and
/// what it prints, the expansion's stdout, written as Python's shutdown
/// writes it.
pub fn run_with(
    argv: &[OsString],
    env: &dyn Fn(&str) -> Option<OsString>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let bytes = |name: &str| env(name).map(OsString::into_vec);
    if let Some(words) = python_text::startup_refusal(&bytes) {
        let _ = err.write_all(words.as_bytes());
        return 1;
    }
    if let Some(words) = text_io_refusal(env) {
        let _ = err.write_all(format!("stick_steps: {words}\n").as_bytes());
        return 1;
    }
    // A limit that Python reads, as it started of it (`startup_refusal`).
    let most = python_text::int_max_str_digits_of(bytes("PYTHONINTMAXSTRDIGITS").as_deref())
        .unwrap_or_default();
    let arguments = match stick_arguments::parse_within(argv, &[], most) {
        Ok(arguments) => arguments,
        Err(refused) => {
            let _ = err.write_all(refused.words().as_bytes());
            return refused.status();
        }
    };
    match steps(&arguments, env) {
        Ok(printed) => shut_down(&printed, set(env, "PYTHONUNBUFFERED").is_some(), out, err),
        Err(failure) => {
            let words = match failure {
                Failure::Exit(words) => words,
                Failure::Refused(words) => banner(&arguments, &words),
                Failure::Unread(words) => format!("stick_steps: {words}"),
                Failure::Raised(raised) => format!("stick_steps: {}", raised.said()),
            };
            let _ = err.write_all(format!("{words}\n").as_bytes());
            1
        }
    }
}

/// The value of the variable `name` in `env`, where it is set to one: an
/// empty one none, as Python takes it.
fn set(env: &dyn Fn(&str) -> Option<OsString>, name: &str) -> Option<String> {
    env(name)
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
}

/// The rule that ends the chase of Python's environment (Sol's re-check of
/// !1455, and the review of !1464): `stick_steps` reads and writes text as
/// Python 3.12 does with its defaults for text I/O, and refuses at startup,
/// naming it, the first Python variable that `env` sets to a value that
/// would change what Python reads or writes here, as Python takes an empty
/// one for none, and runs in an environment that the build may be given
/// (`--action_env`) where none does:
/// - `PYTHONUTF8=0`, which turns UTF-8 mode off in a C locale (its other
///   values, but 1, are CPython's own refusal to start,
///   `python_text::startup_refusal`);
/// - `PYTHONCOERCECLOCALE=warn`, with which Python writes a warning to
///   stderr where its LC_CTYPE locale is C, as the build's actions' is,
///   whatever UTF-8 mode is; refused whatever the locale, as the variables
///   alone can't tell a locale that isn't installed, which falls to C (a
///   refusal, never a departure). Its other values allow or forbid coercing
///   a C locale to a UTF-8 one, under UTF-8 mode, which a C locale turns on
///   and which reads and writes UTF-8 either way;
/// - `PYTHONIOENCODING` whose value isn't UTF-8, which Python fails to start
///   of; whose encoding, the part before its first `:`, names another codec
///   than UTF-8's as Python's codecs look it up (`python_text::is_utf8`); or
///   whose error handler, the part after it, is none that Python registers
///   by default (`HANDLERS`), which Python's development mode
///   (`PYTHONDEVMODE`) refuses to start of as it sets up its standard
///   streams (textio.c, `io_check_errors`), and which is refused outside it
///   too, a refusal where Python would run. UTF-8's codec, or none, with
///   one of those handlers, or none, writes what Python's default does:
///   what the step prints to its stdout is text that Stick's output decoded
///   strictly, of no lone surrogate, which alone a handler writes
///   otherwise, and stderr's handler is backslashreplace whatever the
///   variable says (CPython 3.12's initconfig.c,
///   `config_init_stdio_encoding`; pylifecycle.c, `create_stdio`; and the
///   build's interpreter run under each).
///
/// `PYTHONUNBUFFERED` is followed (`shut_down`); the locale's variables are
/// read (`reads_utf8`); nothing else is asked of the environment.
fn text_io_refusal(env: &dyn Fn(&str) -> Option<OsString>) -> Option<String> {
    let refused = |name: &str| {
        let value = set(env, name).unwrap_or_default();
        Some(format!(
            "the environment sets {name}={value}, which changes how Python reads or writes \
             text, and which this program doesn't follow: run it without {name}"
        ))
    };
    if set(env, "PYTHONUTF8").as_deref() == Some("0") {
        return refused("PYTHONUTF8");
    }
    if set(env, "PYTHONCOERCECLOCALE").as_deref() == Some("warn") {
        return refused("PYTHONCOERCECLOCALE");
    }
    let encoding = env("PYTHONIOENCODING").unwrap_or_default();
    let encoding = encoding.as_bytes();
    let (codec, handler) = match encoding.iter().position(|&byte| byte == b':') {
        Some(at) => (&encoding[..at], &encoding[at + 1..]),
        None => (encoding, &b""[..]),
    };
    let codec_read = codec.is_empty() || python_text::is_utf8(codec);
    let handler_read =
        handler.is_empty() || HANDLERS.iter().any(|known| known.as_bytes() == handler);
    if std::str::from_utf8(encoding).is_err() || !codec_read || !handler_read {
        return refused("PYTHONIOENCODING");
    }
    None
}

/// The error handlers that Python 3.12 registers by default, by their names
/// (`codecs.lookup_error`, Python/codecs.c's `_PyCodecRegistry_Init`), which
/// alone `text_io_refusal` takes of `PYTHONIOENCODING`.
const HANDLERS: [&str; 8] = [
    "strict",
    "ignore",
    "replace",
    "xmlcharrefreplace",
    "backslashreplace",
    "namereplace",
    "surrogateescape",
    "surrogatepass",
];

/// The bytes of the str that Python's `TextIOWrapper` holds before it
/// writes them to its buffer, its `_CHUNK_SIZE`.
const CHUNK: usize = 8192;

/// `printed`, what the step printed, written to `out` as Python's stdout
/// writes it, which a file or a pipe buffers: a str of fewer bytes than
/// `CHUNK` held until the shutdown flushes it, which, where it fails,
/// writes its words and exits 120 (`flush_std_files`, Sol's review of
/// !1455); one of more written as it is printed, whose failure ended the
/// step in a traceback before the shutdown failed to flush it too. Under
/// `PYTHONUNBUFFERED`, `unbuffered`, as Python's `-u`, it writes through,
/// so that a failure is the write's traceback, exiting 1, and the shutdown
/// has nothing to flush (Sol's re-check of !1455). 0 where it is written.
fn shut_down(printed: &str, unbuffered: bool, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if printed.is_empty() {
        return 0;
    }
    match out.write_all(printed.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => 0,
        Err(error) => {
            if unbuffered || printed.len() >= CHUNK {
                let _ = err.write_all(
                    format!("stick_steps: {}\n", stick_failures::os_line(&error)).as_bytes(),
                );
            }
            if unbuffered {
                return 1;
            }
            let _ = err.write_all(stick_failures::unflushed(&error).as_bytes());
            120
        }
    }
}

/// `SystemExit`'s words, `words`, which stick_layout printed alone.
fn exit(words: String) -> Failure {
    Failure::Exit(words)
}

/// stick_layout's `run` of the declarations or the expansion step, its
/// refusals in their order.
fn steps(arguments: &Arguments, env: &dyn Fn(&str) -> Option<OsString>) -> Result<String, Failure> {
    let step = printed(arguments.step());
    if arguments.step() == b"draw" {
        return Err(exit(
            "stick_layout draw: the drawing program draws a layout \
             (//ledare/layout/draw:draw), as the build's actions run it"
                .to_string(),
        ));
    }
    let part_given = arguments.get("--part").is_some();
    if part_given && arguments.get("--subcells").is_some() {
        return Err(exit(format!(
            "stick_layout {step}: --part and --subcells: a drawing is a subcell's or the block's \
             own layout's, a subcell's callees given a --callee each"
        )));
    }
    if !arguments.callees().is_empty() && !part_given {
        return Err(exit(format!(
            "stick_layout {step}: --callee without --part: a callee is given to the subcell that \
             calls it"
        )));
    }
    if arguments.script() {
        return Err(exit(format!(
            "stick_layout {step}: a procedural layout's host writes what this step writes of a \
             diagram: give --diagram"
        )));
    }
    let common = arguments.required(&["--diagram", "--pdk-descriptors", "--images"])?;
    let (given, pdk_descriptors, images) = (common[0], common[1], common[2]);
    if !arguments.child_cells().is_empty() {
        // The placed rows carry the cells' pins, which is all that the
        // front end and the expansion read of them.
        return Err(exit(format!(
            "stick_layout {step}: only `draw` places the children's cells: give --child-cells to \
             it alone"
        )));
    }
    let declarations = arguments.step() == b"declarations";
    if part_given && declarations {
        return Err(exit(
            "stick_layout declarations: the front end reads the whole diagram, and writes each \
             subcell's part: give --part to `expand` and `draw`"
                .to_string(),
        ));
    }
    let part: Option<Part> = arguments.get("--part").map(decoded).transpose()?;
    let diagram = diagram_of(given)?;
    let parameters_text = arguments.get("--parameters-text").unwrap_or_default();
    let message = header(parameters_text, &printed_os(parameters_text))?;
    let variant = [
        arguments
            .get("--variant")
            .unwrap_or_default()
            .to_os_string(),
        arguments.get("--pdk").unwrap_or_default().to_os_string(),
        written(arguments, "--parameters"),
        written(arguments, "--circuit-in"),
        python_path(images),
        written(arguments, "--pdk-descriptor"),
    ];
    let mut line: Vec<OsString> = vec![
        flag("--diagram", diagram.as_os_str()),
        flag("--descriptors", &written(arguments, "--descriptors")),
        flag("--message", OsStr::new(&message)),
        flag("--pdks", arguments.get("--pdks").unwrap_or_default()),
        flag("--pdk-descriptors", &python_path(pdk_descriptors)),
        flag(
            "--variant",
            &OsString::from_vec(variant.join(OsStr::new(":")).into_vec()),
        ),
    ];
    if declarations {
        let given = arguments.required(&["--stick-declarations", "--output", "--statements"])?;
        let subcells = subcells(arguments)?;
        line.push(flag("--output", &python_path(given[1])));
        line.push(flag("--statements", &python_path(given[2])));
        line.push(OsString::from(format!(
            "--subcell-depth={}",
            int_of(arguments.get("--subcell-depth"))
        )));
        if let Some((directory, _, source)) = &subcells {
            line.push(flag("--subcells", directory));
            line.push(flag("--source", source));
        }
        let ran = ran(given[0], &diagram, &line, env)?;
        if ran.status == 1 {
            return Err(Failure::Refused(format!(
                "{}: its stick diagram fails in the variant:\n{}",
                arguments.printed("--block"),
                rstripped(&ran.stdout)
            )));
        }
        if let Some((directory, parts, _)) = &subcells {
            called_parts(directory, parts)?;
        }
        return Ok(String::new());
    }
    let given = arguments.required(&["--stick-expand", "--rows", "--output", "--text"])?;
    line.push(flag("--rows", &python_path(given[1])));
    line.push(flag("--output", &python_path(given[2])));
    line.push(flag("--text", &python_path(given[3])));
    if let Some(part) = arguments.get("--part") {
        line.push(flag("--part", &python_path(part)));
    }
    if let Some(subcells) = arguments.get("--subcells") {
        line.push(flag("--subcells", &python_path(subcells)));
    }
    for callee in arguments.callees() {
        line.push(flag("--callee", &python_path(callee)));
    }
    let ran = ran(given[0], &diagram, &line, env)?;
    if ran.status == 1 {
        // `f"'s subcell {subcell}" if subcell else ""`: a part of no name,
        // none (Sol's review of !1455).
        let of = part
            .filter(|part| !part.name.is_empty())
            .map_or_else(String::new, |part| format!("'s subcell {}", part.name));
        return Err(Failure::Refused(format!(
            "{}: Stick's expansion refuses its diagram{of} on the rows placed:\n{}",
            arguments.printed("--block"),
            rstripped(&ran.stdout)
        )));
    }
    Ok(ran.stdout)
}

/// `--<name>=<value>`, a word of Stick's program's line.
fn flag(name: &str, value: &OsStr) -> OsString {
    let mut word = OsString::from(format!("{name}="));
    word.push(value);
    word
}

/// The value of `name`, a file, as `pathlib` writes it.
fn written(arguments: &Arguments, name: &str) -> OsString {
    python_path(arguments.get(name).unwrap_or_default())
}

/// `--subcell-depth`'s value as `int()` read it and an f-string wrote it,
/// 1 where it isn't given: its digits, Unicode's decimals each its own,
/// without its spaces, its underscores, its zeros before them and a sign of
/// none but a negative number. The parser refused what `int()` doesn't read.
fn int_of(given: Option<&OsStr>) -> String {
    let Some(given) = given else {
        return "1".to_string();
    };
    let text = String::from_utf8_lossy(given.as_bytes());
    let text = text.trim_matches(is_space);
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits
        .chars()
        .filter_map(|c| decimal(c).and_then(|d| char::from_digit(d, 10)))
        .collect();
    let digits = digits.trim_start_matches('0');
    match (digits.is_empty(), negative) {
        (true, _) => "0".to_string(),
        (false, true) => format!("-{digits}"),
        (false, false) => digits.to_string(),
    }
}

/// The directories that the front end writes of the diagram's subcells,
/// `--subcells`, `--parts` and `--source`, each as `pathlib` writes it,
/// given together, or none.
fn subcells(arguments: &Arguments) -> Result<Option<(OsString, OsString, OsString)>, Failure> {
    let given = ["--subcells", "--parts", "--source"].map(|name| arguments.get(name));
    if given.iter().all(Option::is_none) {
        return Ok(None);
    }
    let [Some(directory), Some(parts), Some(source)] = given else {
        return Err(exit(
            "stick_layout declarations: give --subcells, --parts and --source together".to_string(),
        ));
    };
    Ok(Some((
        python_path(directory),
        python_path(parts),
        python_path(source),
    )))
}

/// A run of one of Stick's programs: its exit status, 0 or 1, and its
/// stdout as text.
struct Ran {
    status: i32,
    stdout: String,
}

/// `program`, Stick's, on `line` after its own name, as diagram.py's `_run`
/// ran it on `diagram`: its output read as `text=True` read it, stdout
/// first; an exit of neither 0 nor 1 a RuntimeError, with its stderr.
fn ran(
    program: &OsStr,
    diagram: &Path,
    line: &[OsString],
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Ran, Failure> {
    let named = python_path(program);
    // The step's own stdin, as `subprocess.run` hands it on (Sol's review
    // of !1455), which `output` would close.
    let output = Command::new(&named)
        .args(line)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|error| os_unread(program, program, &error))?;
    let stdout = text(&output.stdout, env)?;
    let stderr = text(&output.stderr, env)?;
    match output.status.code() {
        Some(status @ (0 | 1)) => Ok(Ran { status, stdout }),
        _ => Err(raised(
            Vec::new(),
            "RuntimeError",
            format!(
                "{} on {}: {stderr}",
                printed_os(&python_text::name(&named)),
                printed_os(diagram.as_os_str())
            ),
        )),
    }
}

/// `bytes` as `subprocess.run(text=True)` read them: UTF-8, refused in the
/// UnicodeDecodeError's words, a ValueError, which stick_layout printed
/// after its banner; each `\r\n` and `\r` made `\n`. Bytes other than
/// ASCII's where Python would read them in another encoding than UTF-8
/// (`reads_utf8`) refused, a departure as a refusal.
fn text(bytes: &[u8], env: &dyn Fn(&str) -> Option<OsString>) -> Result<String, Failure> {
    if !bytes.is_ascii() {
        reads_utf8(env).map_err(Failure::Unread)?;
    }
    if let Some(words) = decode_error(bytes) {
        return Err(Failure::Refused(words));
    }
    let text = String::from_utf8_lossy(bytes);
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Whether Python 3.12 reads a child's output as UTF-8 in the environment
/// `env`, as `text=True` reads it in the locale's encoding but in UTF-8
/// mode, of no Python variable that changes text I/O, which `text_io_refusal`
/// refuses first: yes in UTF-8 mode, which `PYTHONUTF8=1` sets, and a C or
/// POSIX locale too; and in a locale whose name gives UTF-8 as its codeset;
/// the locale LC_ALL's, else LC_CTYPE's, else LANG's, else C. Else refused,
/// naming why (Sol's review of !1455). The simplest test that covers what
/// Python reads: a locale that the C library can't set falls to C, so to
/// UTF-8 mode, and one whose name gives no codeset or another is refused,
/// though it may read UTF-8 (as an installed `en_IL` does), which is a
/// refusal, never a departure; and the build's actions, which set no
/// locale, read UTF-8 (CPython 3.12's preconfig.c and pylifecycle.c, and
/// the build's interpreter run under each kind of locale).
fn reads_utf8(env: &dyn Fn(&str) -> Option<OsString>) -> Result<(), String> {
    if set(env, "PYTHONUTF8").as_deref() == Some("1") {
        return Ok(());
    }
    let (named, locale) = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .find_map(|name| set(env, name).map(|locale| (name, locale)))
        .unwrap_or(("LC_CTYPE", "C".to_string()));
    if locale == "C" || locale == "POSIX" {
        return Ok(());
    }
    let codeset = locale.split_once('.').map_or("", |(_, rest)| rest);
    let codeset = codeset
        .split_once('@')
        .map_or(codeset, |(codeset, _)| codeset);
    if codeset.eq_ignore_ascii_case("utf-8") || codeset.eq_ignore_ascii_case("utf8") {
        return Ok(());
    }
    Err(format!(
        "Stick's output isn't ASCII, and Python would read it as the locale's encoding, \
         not UTF-8 ({named}={locale}): give it a UTF-8 locale, or PYTHONUTF8=1"
    ))
}

/// `text` without the whitespace that ends it, as `str.rstrip()` strips it.
fn rstripped(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// Copies the part of each subcell that the front end wrote in `directory`,
/// `level_1/<def>/part.binpb`, to the same path in `parts`, which it makes,
/// as diagram.py's `called_parts` copied them, in their names' order; none
/// where `level_1` isn't there. A copy's directory that is there already,
/// or a part that isn't, ends the step as it ended the Python's.
fn called_parts(directory: &OsStr, parts: &OsStr) -> Result<(), Failure> {
    std::fs::create_dir_all(parts).map_err(|error| os_unread(parts, parts, &error))?;
    let level = PathBuf::from(directory).join("level_1");
    if !stick_failures::is_dir(level.as_os_str(), &level)? {
        return Ok(());
    }
    let listed = |error: std::io::Error| os_unread(level.as_os_str(), level.as_os_str(), &error);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&level)
        .map_err(listed)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(listed)?;
    // `sorted` of the Paths, of one directory: by their names' strs, each
    // byte of no UTF-8 its lone surrogate (Sol's review of !1455).
    found.sort_by_cached_key(|at| code_points(at.file_name().unwrap_or_default().as_bytes()));
    for at in found {
        let name = at.file_name().unwrap_or_default();
        let copy = PathBuf::from(parts).join("level_1").join(name);
        if let Some(parent) = copy.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| os_unread(parent.as_os_str(), parent.as_os_str(), &error))?;
        }
        std::fs::create_dir(&copy)
            .map_err(|error| os_unread(copy.as_os_str(), copy.as_os_str(), &error))?;
        let source = at.join("part.binpb");
        let bytes = std::fs::read(&source)
            .map_err(|error| os_unread(source.as_os_str(), source.as_os_str(), &error))?;
        let target = copy.join("part.binpb");
        std::fs::write(&target, bytes)
            .map_err(|error| os_unread(target.as_os_str(), target.as_os_str(), &error))?;
    }
    Ok(())
}
