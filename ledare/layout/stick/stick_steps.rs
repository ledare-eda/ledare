//! `stick_steps`, the program of a stick diagram's declarations and
//! expansion steps, which the build's actions run in the place of
//! stick_layout.py's since step 8c-2 of proposals/layout_in_rust.md: on the
//! same command line, it runs Stick's front end (`stick_declarations`) or its
//! expansion (`stick_expand`):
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
//! As a native Rust program (decisions/layout_library.md, "The Rust programs
//! behave as Rust programs: ..."; proposals/layout_in_rust.md, step 19c-3):
//!
//! - Ignores CPython startup and text-I/O environment variables (`PYTHONUTF8`,
//!   `PYTHONINTMAXSTRDIGITS`, `PYTHONIOENCODING`, `PYTHONCOERCECLOCALE`,
//!   `PYTHONUNBUFFERED`) and the locale's codeset; reads and writes UTF-8
//!   directly on Rust's streams.
//! - Uses `Path`/`PathBuf` as given without `pathlib` normalization (no
//!   stripping of trailing `/`, collapsing of `//` or `/./`, or `""` -> `"."`).
//! - Opens files by `OsStr`, never through lossy strings; formats non-UTF-8
//!   paths/arguments with lossy U+FFFD in messages only; refuses non-UTF-8
//!   data arguments (`--block`, `--variant`, `--pdk`, `--pdks`) with a plain
//!   "not UTF-8" error.
//! - Parses `--subcell-depth` as a standard signed ASCII `i64` (no Unicode
//!   `Nd` digits, PEP 515 `_`, or 4300-digit cap; out-of-range values refused).
//! - Reports UTF-8 decode failures in Rust's `Utf8Error` wording, keeping the
//!   file's name where the message names it.
//! - Sorts `called_parts` directory entries by `OsStr` (`file_name()`).

use part_rust_proto::ledare::stick::Part;
use python_format::is_space;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::num::IntErrorKind;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use stick_arguments::{Arguments, Refused};
use stick_failures::{Failure, decode, os_line, raised};

#[cfg(test)]
#[path = "stick_steps_tests.rs"]
mod tests;

/// The step that `argv` names run in the process's environment, its output
/// written to `out` and diagnostics to `err`: its exit status.
pub fn run(argv: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    run_with(argv, &|name| std::env::var_os(name), out, err)
}

/// The step that `argv` names run with `_env` (ignored: CPython startup and
/// text-I/O environment variables have no effect).
pub fn run_with(
    argv: &[OsString],
    _env: &dyn Fn(&str) -> Option<OsString>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    // Pass `most = 0` so `stick_arguments::parse_within` does not read
    // `PYTHONINTMAXSTRDIGITS` or enforce a 4300-digit cap; `int_of` below
    // enforces standard signed ASCII `i64` parsing.
    let arguments = match stick_arguments::parse_within(argv, &[], 0) {
        Ok(arguments) => arguments,
        Err(refused) => {
            let _ = err.write_all(refused.words().as_bytes());
            return refused.status();
        }
    };
    let depth = match int_of(arguments.get("--subcell-depth")) {
        Ok(depth) => depth,
        Err(words) => {
            let refused = Refused::Usage(format!("argument --subcell-depth: {words}"));
            let _ = err.write_all(refused.words().as_bytes());
            return refused.status();
        }
    };
    match steps(&arguments, depth) {
        Ok(printed) => write_stdout(&printed, out, err),
        Err(failure) => {
            let words = match failure {
                Failure::Exit(words) => words,
                Failure::Refused(words) => words,
                Failure::Unread(words) => format!("stick_steps: {words}"),
                Failure::Raised(raised) => format!("stick_steps: {}", raised.said()),
            };
            let _ = err.write_all(format!("{words}\n").as_bytes());
            1
        }
    }
}

/// Writes `printed` directly to `out` and flushes it; exits 1 on write error.
fn write_stdout(printed: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if printed.is_empty() {
        return 0;
    }
    match out.write_all(printed.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => 0,
        Err(error) => {
            let _ = err.write_all(format!("stick_steps: {error}\n").as_bytes());
            1
        }
    }
}

/// `SystemExit`'s words, `words`, which stick_layout printed alone.
fn exit(words: String) -> Failure {
    Failure::Exit(words)
}

/// Validates a data argument (a label or name that becomes output data, not
/// a file path) as UTF-8, refusing non-UTF-8 bytes so lossy U+FFFD mapping
/// cannot collide distinct values.
fn utf8_data<'a>(arguments: &'a Arguments, flag: &str) -> Result<&'a str, Failure> {
    let value = arguments.get(flag).unwrap_or_default();
    value
        .to_str()
        .ok_or_else(|| Failure::Unread(format!("{flag} is not UTF-8")))
}

/// Formats an I/O failure on `path` (for input `given`) using the paths as
/// given, lossy U+FFFD for non-UTF-8 bytes, and Rust `{:?}` quoting on both
/// paths so quotes and newlines are escaped and every diagnostic stays on
/// one line.
fn os_failure(given: &OsStr, path: &OsStr, error: &std::io::Error) -> Failure {
    let given_text = given.to_string_lossy();
    let path_text = path.to_string_lossy();
    if error.raw_os_error().is_some() {
        Failure::Unread(format!("{given_text:?}: {}: {path_text:?}", os_line(error)))
    } else {
        Failure::Unread(format!("{given_text:?}: {}", os_line(error)))
    }
}

/// Reads `given` directly by its `OsStr` path (no `pathlib` normalization).
fn read_bytes(given: &OsStr) -> Result<Vec<u8>, Failure> {
    std::fs::read(Path::new(given)).map_err(|error| os_failure(given, given, &error))
}

/// Decodes a `Part` protobuf from `given`, opening it directly by `OsStr`.
fn decode_part(given: &OsStr) -> Result<Part, Failure> {
    let bytes = read_bytes(given)?;
    decode(&bytes).map_err(|_| {
        Failure::Unread(format!(
            "{}: DecodeError: Error parsing message with type 'ledare.stick.Part'",
            given.to_string_lossy()
        ))
    })
}

/// Whether `path` (named by `given`) is a directory, ignoring ENOENT, EBADF,
/// ENOTDIR, and ELOOP and reporting other stat errors.
fn is_dir(given: &OsStr, path: &Path) -> Result<bool, Failure> {
    match std::fs::metadata(path) {
        Ok(found) => Ok(found.is_dir()),
        Err(error) if matches!(error.raw_os_error(), Some(2 | 9 | 20 | 40)) => Ok(false),
        Err(error) => Err(os_failure(given, path.as_os_str(), &error)),
    }
}

/// The diagram that `--diagram` names: the path as given, or, if it is a
/// directory of derived source, its single file (sorted by `file_name()`).
fn diagram_of(given: &OsStr) -> Result<PathBuf, Failure> {
    let at = PathBuf::from(given);
    if !is_dir(given, &at)? {
        return Ok(at);
    }
    let unlisted = |error: std::io::Error| os_failure(given, given, &error);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&at)
        .map_err(unlisted)?
        .map(|entry| entry.map(|entry| at.join(entry.file_name())))
        .collect::<Result<_, _>>()
        .map_err(unlisted)?;
    found.sort_by_key(|path| path.file_name().map(OsStr::to_os_string));
    if found.len() != 1 {
        let named = given.to_string_lossy();
        return Err(Failure::Unread(format!(
            "{named}: ValueError: {named}: the block's own layout's derived source is its one \
             file, not {}",
            found.len()
        )));
    }
    Ok(found.remove(0))
}

/// Reads the `# proto-message:` header from `given` (opened by `OsStr`),
/// reporting invalid UTF-8 in Rust's `Utf8Error` wording with the file's name.
fn header(given: &OsStr) -> Result<String, Failure> {
    let bytes = read_bytes(given)?;
    let named = given.to_string_lossy();
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| Failure::Refused(format!("{named}: {error}")))?;
    stated_parameters::message_of(text, &named).map_err(Failure::Refused)
}

/// Formats `stick_layout`'s refusal banner for a diagram or subcell refusal.
fn banner(
    block: &str,
    pdk: &str,
    step: &str,
    part: Option<&Part>,
    diagram: &Path,
    words: &str,
) -> String {
    let file = diagram
        .file_name()
        .unwrap_or(diagram.as_os_str())
        .to_string_lossy();
    let what = match part {
        Some(part) => format!("its stick diagram's subcell {}", part.name),
        None if file == "layout" => {
            "its stick diagram's own layout, apart from its subcells".to_string()
        }
        None => format!("its stick diagram, {file}"),
    };
    format!(
        "The layout of {block} on {pdk} can't be drawn from {what} (step {step}): nothing that \
         reads the layout can be built until it can.\n{words}"
    )
}

/// stick_layout's `run` of the declarations or the expansion step, its
/// refusals in their order.
fn steps(arguments: &Arguments, depth: i64) -> Result<String, Failure> {
    let step = String::from_utf8_lossy(arguments.step());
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
    // Validate data arguments (labels/names written into outputs) as UTF-8 so
    // non-UTF-8 arguments never collide through lossy mapping.
    let block = utf8_data(arguments, "--block")?;
    let variant_name = utf8_data(arguments, "--variant")?;
    let pdk = utf8_data(arguments, "--pdk")?;
    let pdks = utf8_data(arguments, "--pdks")?;

    let part: Option<Part> = arguments.get("--part").map(decode_part).transpose()?;
    let diagram = diagram_of(given)?;
    let parameters_text = arguments.get("--parameters-text").unwrap_or_default();
    let message = header(parameters_text).map_err(|failure| match failure {
        Failure::Refused(words) => {
            Failure::Refused(banner(block, pdk, &step, part.as_ref(), &diagram, &words))
        }
        other => other,
    })?;
    let variant = [
        OsString::from(variant_name),
        OsString::from(pdk),
        path_arg(arguments, "--parameters"),
        path_arg(arguments, "--circuit-in"),
        images.to_os_string(),
        path_arg(arguments, "--pdk-descriptor"),
    ];
    let mut line: Vec<OsString> = vec![
        flag("--diagram", diagram.as_os_str()),
        flag("--descriptors", &path_arg(arguments, "--descriptors")),
        flag("--message", OsStr::new(&message)),
        flag("--pdks", OsStr::new(pdks)),
        flag("--pdk-descriptors", pdk_descriptors),
        flag(
            "--variant",
            &OsString::from_vec(variant.join(OsStr::new(":")).into_vec()),
        ),
    ];
    let refuse = |words: String| {
        Failure::Refused(banner(block, pdk, &step, part.as_ref(), &diagram, &words))
    };
    if declarations {
        let given = arguments.required(&["--stick-declarations", "--output", "--statements"])?;
        let subcells = subcells(arguments)?;
        line.push(flag("--output", given[1]));
        line.push(flag("--statements", given[2]));
        line.push(OsString::from(format!("--subcell-depth={depth}")));
        if let Some((directory, _, source)) = &subcells {
            line.push(flag("--subcells", directory));
            line.push(flag("--source", source));
        }
        let ran = ran(given[0], &diagram, &line).map_err(|failure| match failure {
            Failure::Refused(words) => refuse(words),
            other => other,
        })?;
        if ran.status == 1 {
            return Err(refuse(format!(
                "{block}: its stick diagram fails in the variant:\n{}",
                rstripped(&ran.stdout)
            )));
        }
        if let Some((directory, parts, _)) = &subcells {
            called_parts(directory, parts)?;
        }
        return Ok(String::new());
    }
    let given = arguments.required(&["--stick-expand", "--rows", "--output", "--text"])?;
    line.push(flag("--rows", given[1]));
    line.push(flag("--output", given[2]));
    line.push(flag("--text", given[3]));
    if let Some(part) = arguments.get("--part") {
        line.push(flag("--part", part));
    }
    if let Some(subcells) = arguments.get("--subcells") {
        line.push(flag("--subcells", subcells));
    }
    for callee in arguments.callees() {
        line.push(flag("--callee", callee));
    }
    let ran = ran(given[0], &diagram, &line).map_err(|failure| match failure {
        Failure::Refused(words) => refuse(words),
        other => other,
    })?;
    if ran.status == 1 {
        let of = part
            .as_ref()
            .filter(|part| !part.name.is_empty())
            .map_or_else(String::new, |part| format!("'s subcell {}", part.name));
        return Err(refuse(format!(
            "{block}: Stick's expansion refuses its diagram{of} on the rows placed:\n{}",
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

/// The value of `name`, a path argument used as given (no `pathlib`
/// normalization).
fn path_arg(arguments: &Arguments, name: &str) -> OsString {
    arguments.get(name).unwrap_or_default().to_os_string()
}

/// Parses `--subcell-depth` as a standard signed ASCII `i64` (1 when omitted),
/// without Unicode `Nd` digits, PEP 515 `_`, or the 4300-digit cap; refuses
/// non-UTF-8 values and values out of range for `i64`.
fn int_of(given: Option<&OsStr>) -> Result<i64, String> {
    let Some(given) = given else {
        return Ok(1);
    };
    let text = given.to_str().ok_or_else(|| "not UTF-8".to_string())?;
    text.parse::<i64>().map_err(|error| match error.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => {
            format!("value '{text}' is out of range")
        }
        _ => format!("invalid integer value '{text}': {error}"),
    })
}

/// The directories that the front end writes of the diagram's subcells,
/// `--subcells`, `--parts` and `--source`, used as given, given together or
/// none.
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
        directory.to_os_string(),
        parts.to_os_string(),
        source.to_os_string(),
    )))
}

/// A run of one of Stick's programs: its exit status, 0 or 1, and its
/// stdout as text.
struct Ran {
    status: i32,
    stdout: String,
}

/// `program`, Stick's, on `line` after its own name, run on `diagram`: its
/// output decoded as UTF-8 (stdout first); an exit of neither 0 nor 1 a
/// RuntimeError, with its stderr.
fn ran(program: &OsStr, diagram: &Path, line: &[OsString]) -> Result<Ran, Failure> {
    // Inherit stdin so a diagram piped in reaches the child.
    let output = Command::new(program)
        .args(line)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|error| os_failure(program, program, &error))?;
    let stdout = text(&output.stdout)?;
    let stderr = text(&output.stderr)?;
    match output.status.code() {
        Some(status @ (0 | 1)) => Ok(Ran { status, stdout }),
        _ => {
            let program_name = Path::new(program)
                .file_name()
                .unwrap_or(program)
                .to_string_lossy();
            Err(raised(
                Vec::new(),
                "RuntimeError",
                format!(
                    "{program_name} on {}: {stderr}",
                    diagram.as_os_str().to_string_lossy()
                ),
            ))
        }
    }
}

/// Decodes Stick's output as UTF-8, reporting invalid bytes in Rust's
/// `Utf8Error` wording, and normalizes `\r\n` and `\r` line endings to `\n`.
fn text(bytes: &[u8]) -> Result<String, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|error| Failure::Refused(error.to_string()))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// `text` without trailing whitespace.
fn rstripped(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// Copies the part of each subcell that the front end wrote in `directory`,
/// `level_1/<def>/part.binpb`, to the same path in `parts`, which it makes,
/// sorted by `OsStr` (`file_name()`); none where `level_1` isn't there.
fn called_parts(directory: &OsStr, parts: &OsStr) -> Result<(), Failure> {
    std::fs::create_dir_all(Path::new(parts)).map_err(|error| os_failure(parts, parts, &error))?;
    let level = PathBuf::from(directory).join("level_1");
    if !is_dir(level.as_os_str(), &level)? {
        return Ok(());
    }
    let listed = |error: std::io::Error| os_failure(level.as_os_str(), level.as_os_str(), &error);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&level)
        .map_err(listed)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(listed)?;
    found.sort_by_key(|at| at.file_name().map(OsStr::to_os_string));
    for at in found {
        let name = at.file_name().unwrap_or_default();
        let copy = PathBuf::from(parts).join("level_1").join(name);
        if let Some(parent) = copy.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| os_failure(parent.as_os_str(), parent.as_os_str(), &error))?;
        }
        std::fs::create_dir(&copy)
            .map_err(|error| os_failure(copy.as_os_str(), copy.as_os_str(), &error))?;
        let source = at.join("part.binpb");
        let bytes = std::fs::read(&source)
            .map_err(|error| os_failure(source.as_os_str(), source.as_os_str(), &error))?;
        let target = copy.join("part.binpb");
        std::fs::write(&target, bytes)
            .map_err(|error| os_failure(target.as_os_str(), target.as_os_str(), &error))?;
    }
    Ok(())
}
