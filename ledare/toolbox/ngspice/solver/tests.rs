// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the kernel whose Python semantics Rust's don't share, and
//! its running of ngspice, with a stand-in. kernel_test.py holds the whole
//! kernel's plots to ngspice's raw plots, value for value, bit for bit, and
//! its messages to those that the Python kernel wrote.

use super::*;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::time::SystemTime;

use buffa::{EnumValue, MessageField};
use request_rust_proto::ledare::toolbox::ngspice::{ListedDevice, Named, ReadBack, Table};
use result_rust_proto::ledare::sim::{Device, DeviceValue, Devices};
use vector_rust_proto::ledare::sim::Vector as Labelled;

/// The table of a plot's vectors `names`, as ngspice names them, each once:
/// `time` and `frequency` as themselves, and each other a net's voltage, its
/// path the name within `v(...)`, or the name itself.
fn table_of<'a>(names: impl IntoIterator<Item = &'a str>) -> Table {
    let mut seen = std::collections::BTreeSet::new();
    let vectors = names
        .into_iter()
        .filter(|name| seen.insert(name.to_string()))
        .map(|name| {
            let (quantity, path, kind, unit) = match name {
                "time" => ("time", Vec::new(), "time", "s"),
                "frequency" => ("frequency", Vec::new(), "frequency", "Hz"),
                _ => {
                    let net = name
                        .strip_prefix("v(")
                        .and_then(|rest| rest.strip_suffix(')'))
                        .unwrap_or(name);
                    ("voltage", vec![net.to_string()], "voltage", "V")
                }
            };
            Named {
                ngspice: name.to_string(),
                vector: MessageField::some(Labelled {
                    quantity: quantity.to_string(),
                    path,
                    kind: kind.to_string(),
                    unit: unit.to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            }
        })
        .collect();
    Table {
        vectors,
        ..Default::default()
    }
}

/// A plot output `name` of `role`, whose plot's name begins with `prefix`,
/// of the request's first table, its file its name with `.raw` replaced by
/// `.arrow`.
fn plot_output(name: &str, prefix: &str, role: &str) -> Output {
    Output {
        name: name.to_string(),
        kind: EnumValue::from(output::Kind::PLOT),
        plot_prefix: prefix.to_string(),
        role: role.to_string(),
        table: 0,
        result: name.replace(".raw", ".arrow"),
        ..Default::default()
    }
}

/// A listing `name` of the devices that its result `result` names.
fn listing_output(name: &str, result: &str) -> Output {
    Output {
        name: name.to_string(),
        kind: EnumValue::from(output::Kind::LISTING),
        result: result.to_string(),
        ..Default::default()
    }
}

/// `execute` of `request`'s encoding.
fn executed(
    request: &SessionRequest,
    model_root: &Path,
    solver: &Solver,
    files: &Files,
) -> Result<(), Error> {
    execute(&request.encode_to_vec(), model_root, solver, files)
}

fn raw(date: &str, command: &str) -> Vec<u8> {
    let mut raw = format!(
        "Title: fixed\nDate: {date}\nCommand: {command}\n\
         Plotname: Operating Point\nFlags: real\nNo. Variables: 1\n\
         No. Points: 1\nVariables:\n\t0\tV(Out)\tvoltage\nBinary:\n"
    )
    .into_bytes();
    raw.extend_from_slice(&1.25f64.to_le_bytes());
    raw
}

#[test]
fn digests_are_sha256_in_lowercase_hex() {
    // SHA-256 of the empty string, as an empty request encodes as no bytes.
    assert_eq!(
        digest(&SessionRequest::default().encode_to_vec()),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn a_plots_file_is_its_outputs_result_a_basename_ending_with_arrow() {
    let plot = |result: &str| Output {
        result: result.to_string(),
        ..plot_output("0_0.raw", "transient", "tran")
    };
    assert_eq!(plot_file(&plot("m0_7_0.arrow")), Some("m0_7_0.arrow"));
    assert_eq!(plot_file(&plot("0_op.arrow")), Some("0_op.arrow"));
    assert_eq!(plot_file(&plot(".arrow")), None);
    assert_eq!(plot_file(&plot("arrow")), None);
    assert_eq!(plot_file(&plot("0_op.raw")), None);
    assert_eq!(plot_file(&plot("plots/0_op.arrow")), None);
    assert_eq!(plot_file(&plot("..arrow")), Some("..arrow"));
    assert_eq!(
        plot_file(&listing_output("0_devices.show", "0_devices.arrow")),
        None
    );
}

#[test]
fn a_header_gives_its_plots_name_and_vectors_as_raw_plot_reads_them() {
    let data = raw("today", "/a/deck.cir");
    let mut input = data.as_slice();
    let header = read_header(&mut input, data.len() as u64).unwrap().unwrap();
    // The reader is left at the plot's first value.
    assert_eq!(input, 1.25f64.to_le_bytes());
    let (plot, points) = header.plot(8, "operating point").unwrap();
    assert_eq!(points, 1);
    assert_eq!(
        plot,
        Plot {
            name: "Operating Point".to_string(),
            complex: false,
            // Its name in lower case, as ngspice writes it and `raw_plot`
            // reads it; its kind the line's third word.
            vectors: vec![Vector {
                name: "v(out)".to_string(),
                kind: "voltage".to_string(),
                unit: String::new(),
            }],
        }
    );
    let complex = headed(
        b"Plotname: AC Analysis\nFlags: complex\nNo. Variables: 2\nNo. Points: 3\n\
        Variables:\n\t0\tfrequency\tfrequency grid=3\n\t1\tv(out)\n",
    );
    let (plot, points) = complex.plot(96, "ac analysis").unwrap();
    assert_eq!(points, 3);
    assert!(plot.complex);
    let kinds: Vec<&str> = plot.vectors.iter().map(|v| v.kind.as_str()).collect();
    assert_eq!(kinds, ["frequency", ""]);
    // A variable's line of no name fails the session.
    let unnamed =
        headed(b"Plotname: Operating Point\nNo. Variables: 1\nNo. Points: 1\nVariables:\n\t0\n");
    assert_eq!(
        unnamed.plot(8, "operating point"),
        Err("raw plot has an invalid variable line".to_string())
    );
    // No line `Binary:`, no binary plot.
    assert_eq!(parsed_header(b"Title: x\nValues:\n0 1\n"), None);
    assert_eq!(parsed_header(b"Title: x\n"), None);
}

/// The header of `header`, a raw plot's header without its `Binary:\n`.
fn headed(header: &[u8]) -> Header {
    let mut data = header.to_vec();
    data.extend_from_slice(BINARY);
    parsed_header(&data).expect("a binary plot's header")
}

/// `data` without the ASCII whitespace at its ends, as Python's
/// `bytes.strip()` strips it.
fn strip(data: &[u8]) -> &[u8] {
    let space = |byte: &u8| b" \t\n\r\x0b\x0c".contains(byte);
    let start = data
        .iter()
        .position(|byte| !space(byte))
        .unwrap_or(data.len());
    let end = data
        .iter()
        .rposition(|byte| !space(byte))
        .map_or(start, |at| at + 1);
    &data[start..end]
}

/// The integer that Python's `int(text)` reads from stripped `text`: an
/// optional sign, then decimal digits that single underscores may separate;
/// None where `int` raises. One beyond i128 saturates, as only its sign and
/// that it matches no payload's length matter.
fn python_int(text: &[u8]) -> Option<i128> {
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || digits[0] == b'_' || digits[digits.len() - 1] == b'_' {
        return None;
    }
    let mut value: i128 = 0;
    let mut underscore = false;
    for &byte in digits {
        if byte == b'_' {
            if underscore {
                return None;
            }
            underscore = true;
            continue;
        }
        underscore = false;
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value
            .saturating_mul(10)
            .saturating_add(i128::from(byte - b'0'));
    }
    Some(if negative { -value } else { value })
}

/// `data`'s lines, as Python's `bytes.splitlines` splits them: at `\n`,
/// `\r\n` and `\r`, with no empty line after a last separator.
fn byte_lines(data: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < data.len() {
        match data[at] {
            b'\n' => {
                lines.push(&data[start..at]);
                start = at + 1;
            }
            b'\r' => {
                lines.push(&data[start..at]);
                if data.get(at + 1) == Some(&b'\n') {
                    at += 1;
                }
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < data.len() {
        lines.push(&data[start..]);
    }
    lines
}

/// The oracle of the kernel's reading of a header: the plot that the bytes
/// before a raw plot's first `Binary:\n`, `header`, describe, as the Python
/// kernel checked them, held whole: its lines split as Python splits bytes,
/// its fields a dict of each line's stripped key and value at its first
/// colon, its variables the lines that begin with a tab or a space.
fn oracle(header: &[u8], payload: u64, prefix: &str) -> Result<(Plot, usize), String> {
    let lines = byte_lines(header);
    let mut fields: HashMap<&[u8], &[u8]> = HashMap::new();
    for line in &lines {
        if let Some(colon) = line.iter().position(|&byte| byte == b':') {
            fields.insert(strip(&line[..colon]), strip(&line[colon + 1..]));
        }
    }
    let invalid = || "invalid raw plot header".to_string();
    let number = |key: &[u8]| fields.get(key).and_then(|value| python_int(value));
    let count = number(b"No. Variables").ok_or_else(invalid)?;
    let points = number(b"No. Points").ok_or_else(invalid)?;
    let name = fields
        .get(b"Plotname".as_slice())
        .filter(|value| value.is_ascii())
        .map(|value| String::from_utf8_lossy(value).into_owned())
        .ok_or_else(invalid)?;
    if !name.to_ascii_lowercase().starts_with(prefix) || count < 1 || points < 1 {
        return Err(format!(
            "expected {}, received {}",
            python_repr(prefix),
            python_repr(&name)
        ));
    }
    let flags = fields.get(b"Flags".as_slice()).copied().unwrap_or(b"");
    let complex = flags.windows(7).any(|window| window == b"complex");
    let width: u128 = if complex { 16 } else { 8 };
    let length = (count as u128)
        .checked_mul(points as u128)
        .and_then(|values| values.checked_mul(width));
    if length != Some(u128::from(payload)) {
        return Err("raw plot has an invalid binary payload length".to_string());
    }
    let variables: Vec<&[u8]> = lines
        .into_iter()
        .filter(|line| line.starts_with(b"\t") || line.starts_with(b" "))
        .collect();
    if variables.len() as i128 != count {
        return Err("raw plot has an invalid variable count".to_string());
    }
    let mut vectors = Vec::with_capacity(variables.len());
    for line in variables {
        let line = String::from_utf8_lossy(line);
        let words: Vec<&str> = line.split_whitespace().collect();
        let [_, name, rest @ ..] = words.as_slice() else {
            return Err("raw plot has an invalid variable line".to_string());
        };
        vectors.push(Vector {
            name: name.to_ascii_lowercase(),
            kind: rest.first().copied().unwrap_or("").to_string(),
            unit: String::new(),
        });
    }
    let points = usize::try_from(points).map_err(|_| invalid())?;
    Ok((
        Plot {
            name,
            complex,
            vectors,
        },
        points,
    ))
}

#[test]
fn a_header_is_read_as_the_python_kernel_read_it_held_whole() {
    // Headers that take every branch of the Python's reading, each before
    // a payload of 8 bytes and of 16, read a line at a time and held to the
    // oracle's reading of them whole.
    let base = "Title: * a bench\nDate: today\nPlotname: Operating Point\nFlags: real\n\
                No. Variables: 1\nNo. Points: 1\nCommand: ngspice\nVariables:\n\t0\tv(out)\tvoltage\n";
    let headers: Vec<Vec<u8>> = vec![
        base.as_bytes().to_vec(),
        base.replace('\n', "\r\n").into_bytes(),
        base.replace('\n', "\r").into_bytes(),
        base.replace("Title: * a bench\n", "\n\n\r\n\r")
            .into_bytes(),
        // A field given twice: the later one's.
        format!("Plotname: AC Analysis\n{base}").into_bytes(),
        format!("{base}Plotname: AC Analysis\n").into_bytes(),
        // Keys that strip to the field's, and ones that don't.
        base.replace("No. Points: 1", " \tNo. Points \t:\t 1 ")
            .into_bytes(),
        base.replace("No. Points: 1", "No.  Points: 1").into_bytes(),
        base.replace("No. Points: 1", "No.\tPoints: 1").into_bytes(),
        base.replace("No. Points: 1", "No. Points:: 1").into_bytes(),
        base.replace("No. Points: 1", "No. Points: +1_0")
            .into_bytes(),
        base.replace("No. Points: 1", "Xo. Points: 1").into_bytes(),
        base.replace("No. Variables: 1", "No. Variables: 1.0")
            .into_bytes(),
        base.replace("No. Variables: 1", "No. Variables: 2")
            .into_bytes(),
        base.replace("No. Variables: 1", "No. Variables: 0")
            .into_bytes(),
        base.replace("Flags: real", "Flags: complex").into_bytes(),
        base.replace("Flags: real", "Flags:real complex\nFlags: real")
            .into_bytes(),
        base.replace(
            "Plotname: Operating Point",
            "Plotname: Operating Point \u{b5}",
        )
        .into_bytes(),
        base.replace("Plotname: Operating Point", "Plotname:")
            .into_bytes(),
        base.replace("Plotname: Operating Point\n", "").into_bytes(),
        // Variables' lines: a field's among them, one of a name alone, of
        // a kind and more, of a space, and too many.
        base.replace("\t0\tv(out)\tvoltage\n", "\tNo. Points: 1\n")
            .into_bytes(),
        base.replace("\t0\tv(out)\tvoltage", "\t0").into_bytes(),
        base.replace("\t0\tv(out)\tvoltage", " 0 V(Out) voltage dims=1")
            .into_bytes(),
        format!("{base}\t1\tv(in)\tvoltage\n").into_bytes(),
        format!("{base}\n").into_bytes(),
        // The header's end in a line: its bytes before `Binary:` are its
        // last line, as Python's slice and `splitlines` leave them.
        base.trim_end_matches('\n').as_bytes().to_vec(),
        format!("{base}Flags: complex").into_bytes(),
        format!("{base}Flags:").into_bytes(),
        format!("{base}\r").into_bytes(),
        format!("{base}Binar").into_bytes(),
    ];
    for header in &headers {
        let found = headed(header);
        for payload in [8, 16] {
            for prefix in ["operating point", "ac analysis"] {
                assert_eq!(
                    found.clone().plot(payload, prefix),
                    oracle(header, payload, prefix),
                    "{:?}, {payload}, {prefix}",
                    String::from_utf8_lossy(header)
                );
            }
        }
        assert_eq!(found.length, header.len() as u64, "{header:?}");
    }
}

/// The test binary's allocator: the system's, counting what each thread
/// holds of it and the most that it held (`held_at_most`).
struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

/// Counts `taken` bytes more held by this thread, less `given` back.
fn count(taken: usize, given: usize) {
    let _ = HELD.try_with(|held| {
        let now = (held.get() + taken).saturating_sub(given);
        held.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

// SAFETY: each call is the system allocator's, with the same arguments;
// the counting allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let found = unsafe { System.alloc(layout) };
        if !found.is_null() {
            count(layout.size(), 0);
        }
        found
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let found = unsafe { System.alloc_zeroed(layout) };
        if !found.is_null() {
            count(layout.size(), 0);
        }
        found
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) };
        count(0, layout.size());
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let found = unsafe { System.realloc(at, layout, size) };
        if !found.is_null() {
            count(size, layout.size());
        }
        found
    }
}

/// What `run` returns, and the most bytes that this thread held of the
/// allocator while it ran beyond what it held before.
fn held_at_most<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.with(Cell::get);
    PEAK.with(|peak| peak.set(before));
    let found = run();
    (found, PEAK.with(Cell::get) - before)
}

/// An endless source of `line`, counting what it served.
struct Endless {
    line: &'static [u8],
    at: usize,
    served: u64,
}

impl Read for Endless {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        while written < into.len() {
            let left = &self.line[self.at..];
            let taken = left.len().min(into.len() - written);
            into[written..written + taken].copy_from_slice(&left[..taken]);
            written += taken;
            self.at = (self.at + taken) % self.line.len();
        }
        self.served += written as u64;
        Ok(written)
    }
}

/// A raw plot of `variables` real vectors named `names(i)` and of
/// `points` points, its title `title`.
fn wide(title: &str, variables: usize, points: usize, names: impl Fn(usize) -> String) -> Vec<u8> {
    let mut raw = format!(
        "Title: {title}\nDate: today\nPlotname: Transient Analysis\nFlags: real\n\
         No. Variables: {variables}\nNo. Points: {points}\nVariables:\n"
    )
    .into_bytes();
    for index in 0..variables {
        raw.extend_from_slice(format!("\t{index}\t{}\tvoltage\n", names(index)).as_bytes());
    }
    raw.extend_from_slice(BINARY);
    for point in 0..points * variables {
        raw.extend_from_slice(&(point as f64).to_le_bytes());
    }
    raw
}

/// The file at `path`, created, as a session's are.
fn create(path: &Path) -> Result<File, Error> {
    File::create_new(path).map_err(|cause| Error::Io(format!("{}: {cause}", path.display())))
}

/// What `convert` does of the raw plot `data`, a transient's, in a file of
/// the test's directory `name`, and the most that it held meanwhile: the
/// Arrow file's bytes, or why it failed.
fn converted(name: &str, data: &[u8]) -> (Result<Vec<u8>, String>, usize) {
    let directory = scratch(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("0_0.raw");
    fs::write(&path, data).unwrap();
    let written = directory.join("0_0.arrow");
    // The table of the plot's vectors, made before what it holds is counted.
    let table = parsed_header(data).map_or_else(Table::default, |header| {
        table_of(header.vectors.iter().map(|vector| vector.name.as_str()))
    });
    let output = plot_output("0_0.raw", "transient", "tran");
    let tables = [table];
    let (found, held) = held_at_most(|| convert(&path, &output, &tables, || create(&written)));
    let found = match found {
        Ok(()) => Ok(fs::read(&written).unwrap()),
        Err(PlotError::Failed(why)) => Err(why),
        Err(PlotError::Io(cause)) => panic!("{cause}"),
        Err(PlotError::Kernel(error)) => panic!("{error}"),
    };
    fs::remove_dir_all(&directory).unwrap();
    (found, held)
}

/// What reading a header holds beside what it keeps of it: its reader's
/// buffer and the state of a line.
const BESIDE: usize = 1 << 20;

#[test]
fn a_header_keeps_only_what_the_kernel_uses_of_it() {
    let small = wide("* a bench", 2, 3, |index| format!("v(n{index})"));
    // What converting the small plot alone holds: its header, its reader's
    // buffer and the writer's batches.
    let (plain, alone) = converted("kernel-plain", &small);
    let plain = plain.expect("a plot");
    // Lines that it doesn't use, of any length, before or among the fields:
    // the same plot, holding none of them.
    let mut blank = vec![b'\n'; 64 << 20];
    blank.extend_from_slice(&small);
    for (name, data) in [
        ("kernel-blank", blank),
        (
            "kernel-title-70k",
            wide(&"t".repeat(70 << 10), 2, 3, |i| format!("v(n{i})")),
        ),
        (
            "kernel-title-1m",
            wide(&"t".repeat(1 << 20), 2, 3, |i| format!("v(n{i})")),
        ),
        ("kernel-command", {
            let mut data = format!("Command: {}\n", "c".repeat(16 << 20)).into_bytes();
            data.extend_from_slice(&small);
            data
        }),
    ] {
        let (found, held) = converted(name, &data);
        assert_eq!(found.as_ref(), Ok(&plain), "{name}");
        assert!(held <= alone + BESIDE, "{name}: {held} where alone {alone}");
    }

    // A wide plot of long names, whose header passes 64 MiB: its header
    // read holding its names once, and its plot written, its names whole,
    // holding what the writer's schema holds of them besides: each name
    // twice, a field's and its metadata's, and its encoding, which a
    // flatbuffer's builder grows by doubling, for the schema's message and
    // the footer's.
    let names = |index: usize| format!("v(x{index}.{})", "n".repeat(70 << 10));
    let data = wide("* wide", 1000, 1, names);
    let named: usize = (0..1000).map(|index| names(index).len()).sum();
    let (header, held) = held_at_most(|| parsed_header(&data).expect("its header"));
    assert!(header.length > 64 << 20);
    assert!(held <= named + BESIDE, "{held} of names of {named}");
    let (plot, _) = header.plot(8000, "transient").expect("its plot");
    assert_eq!(plot.vectors[999].name, names(999));
    drop(plot);
    let (found, held) = converted("kernel-wide", &data);
    assert!(found.is_ok());
    assert!(held <= 12 * named + alone, "{held} of names of {named}");
}

#[test]
fn of_a_line_it_retains_only_what_it_uses() {
    // A variable's line whose kind a long annotation follows, and fields
    // that it uses of long values: the same plot, holding none of the
    // annotation and only what it uses of each field.
    let small = wide("* a bench", 2, 3, |index| format!("v(n{index})"));
    let (plain, alone) = converted("kernel-retained-plain", &small);
    let plain = plain.expect("a plot");
    let long = "a".repeat(16 << 20);
    let at = small
        .windows(BINARY.len())
        .position(|w| w == BINARY)
        .unwrap();
    let header = String::from_utf8(small[..at].to_vec()).unwrap();
    let mut annotated = header
        .replace("\tv(n1)\tvoltage\n", &format!("\tv(n1)\tvoltage {long}\n"))
        .into_bytes();
    annotated.extend_from_slice(&small[at..]);
    let with_fields = |fields: &str| {
        let mut data = small[..at].to_vec();
        data.extend_from_slice(fields.as_bytes());
        data.extend_from_slice(&small[at..]);
        data
    };
    for (name, data) in [
        ("kernel-annotated", annotated),
        (
            "kernel-flags",
            with_fields(&format!("Flags: real {long}\n")),
        ),
        (
            "kernel-name-spaces",
            with_fields(&format!(
                "Plotname: Transient Analysis{}\n",
                " ".repeat(16 << 20)
            )),
        ),
    ] {
        let (found, held) = converted(name, &data);
        assert_eq!(found.as_ref(), Ok(&plain), "{name}");
        assert!(held <= alone + BESIDE, "{name}: {held} where alone {alone}");
    }
    // A count of many digits reads as Python's `int` reads it, saturated,
    // holding none of them: here, a payload that it can't be.
    let (found, held) = converted(
        "kernel-count",
        &with_fields(&format!("No. Points: {}\n", "9".repeat(16 << 20))),
    );
    assert_eq!(
        found,
        Err("raw plot has an invalid binary payload length".to_string())
    );
    assert!(held <= alone + BESIDE, "{held} where alone {alone}");
}

#[test]
fn a_variables_words_are_split_alike_wherever_a_buffer_ends() {
    // Names with an invalid sequence, a Unicode separator after a name and
    // after a kind, and a character of four bytes: read through buffers of
    // each size from 1 byte, so that a buffer ends inside each of them and
    // between each name and the separator after it, and held to the
    // oracle's reading, `from_utf8_lossy` and `split_whitespace` of the
    // whole header.
    let mut header = b"Plotname: Operating Point\nFlags: real\nNo. Variables: 4\n\
        No. Points: 1\nVariables:\n"
        .to_vec();
    for line in [
        b"\t0\tv(a\xe2\x82)\tvoltage\n".as_slice(),
        b"\t1\tv(b)\xe2\x80\xa8current\n",
        b"\t2\tv(\xf0\x9f\x98\x80c)\tvoltage\xc2\x85extra\n",
        b"\t3\tv(d\xf0\x9f)\xe3\x80\x80\xed\xa0\x80kind\n",
    ] {
        header.extend_from_slice(line);
    }
    let mut data = header.clone();
    data.extend_from_slice(BINARY);
    data.extend_from_slice(&[0; 32]);
    let expected = oracle(&header, 32, "operating point");
    let names: Vec<String> = expected
        .as_ref()
        .expect("the oracle's plot")
        .0
        .vectors
        .iter()
        .map(|vector| vector.name.clone())
        .collect();
    assert_eq!(names[1], "v(b)");
    assert_eq!(names[0], "v(a\u{fffd})");
    for capacity in 1..=48 {
        let mut input = BufReader::with_capacity(capacity, data.as_slice());
        let found = read_header(&mut input, data.len() as u64)
            .unwrap()
            .expect("a binary plot's header");
        assert_eq!(found.plot(32, "operating point"), expected, "{capacity}");
    }
}

#[test]
fn a_count_is_read_as_python_reads_one() {
    for text in [
        "12",
        " 12 ",
        "\t+7\x0b",
        "-3",
        "007",
        "1_000",
        "",
        " ",
        "-",
        "+ 5",
        "_1",
        "1_",
        "1__0",
        "1.0",
        "0x10",
        "1 2",
        "12a",
        "\x0c42\x0c",
    ] {
        let read = text.bytes().fold(Count::Lead, Count::take).value();
        assert_eq!(read, python_int(strip(text.as_bytes())), "{text:?}");
    }
    let many = "9".repeat(60);
    let read = many.bytes().fold(Count::Lead, Count::take).value();
    assert_eq!(read, Some(i128::MAX));
}

#[test]
fn headers_that_ngspice_never_writes_are_refused_with_the_kernels_words() {
    // Where the kernel on main passed a plot on for its reader to refuse,
    // or read past what it refuses now; each is a session that fails, in
    // words that the kernel has.
    let base = "Title: * a bench\nPlotname: Operating Point\nFlags: real\n\
                No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\n";
    let failed = |header: String| {
        let mut data = header.into_bytes();
        data.extend_from_slice(BINARY);
        data.extend_from_slice(&1.5f64.to_le_bytes());
        let directory = scratch("kernel-never");
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("0_0.raw");
        fs::write(&path, data).unwrap();
        let written = directory.join("0_0.arrow");
        let output = plot_output("0_0.raw", "operating point", "op");
        let tables = [table_of(["v(out)"])];
        let found = match convert(&path, &output, &tables, || create(&written)) {
            Err(PlotError::Failed(why)) => why,
            Err(PlotError::Io(cause)) => panic!("{cause}"),
            Err(PlotError::Kernel(error)) => panic!("{error}"),
            Ok(()) => panic!("converted"),
        };
        fs::remove_dir_all(&directory).unwrap();
        found
    };
    // A variable's line of an index alone.
    assert_eq!(
        failed(base.replace("\t0\tv(out)\tvoltage", "\t0")),
        "raw plot has an invalid variable line"
    );
    // Variables listed before their count is declared, or a count raised
    // after them.
    assert_eq!(
        failed(base.replace(
            "No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\n",
            "No. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\nNo. Variables: 1\n"
        )),
        "raw plot has an invalid variable count"
    );
    assert_eq!(
        failed(base.replace("No. Variables: 1\n", "No. Variables: 0\n") + "No. Variables: 1\n"),
        "raw plot has an invalid variable count"
    );
    // A line `Values:` before the header's `Binary:`.
    assert_eq!(
        failed(base.replace("Variables:\n", "Values:\nVariables:\n")),
        "ngspice did not write a binary raw plot"
    );
}

#[test]
fn a_file_that_isnt_a_binary_plot_fails_its_session_holding_nothing_of_it() {
    // A plot written as text: refused at its `Values:` line, reading no
    // further, though its values would be variables' lines.
    let line = b" 0\t1.000000000000000e-09\t3.300000000000000e+00\t-0.000000000000000e+00\n";
    let mut values = BufReader::new(Endless {
        line,
        at: 0,
        served: 0,
    });
    let mut text = b"Title: * a bench\nPlotname: Transient Analysis\nNo. Variables: 4\nValues:\n"
        .chain(&mut values);
    let (found, held) = held_at_most(|| read_header(&mut text, u64::MAX).unwrap());
    assert_eq!(found, None);
    assert!(held <= BESIDE, "{held}");
    assert!(values.get_ref().served <= 1 << 16);
    let mut data = b"Title: * a bench\nPlotname: Transient Analysis\nValues:\n".to_vec();
    for _ in 0..1000 {
        data.extend_from_slice(line);
    }
    let (found, _) = converted("kernel-text", &data);
    assert_eq!(
        found,
        Err("ngspice did not write a binary raw plot".to_string())
    );

    // A file of neither: read to its end, holding nothing of it, a line
    // without end and lines that list variables alike.
    for line in [b"x".as_slice(), b"\t0\tv(n)\tvoltage\n"] {
        let mut endless = BufReader::new(Endless {
            line,
            at: 0,
            served: 0,
        });
        let (found, held) = held_at_most(|| read_header(&mut endless, 64 << 20).unwrap());
        assert_eq!(found, None);
        assert!(held <= BESIDE, "{held}");
    }
    let (found, held) = converted("kernel-neither", &vec![b'x'; 32 << 20]);
    assert_eq!(
        found,
        Err("ngspice did not write a binary raw plot".to_string())
    );
    assert!(held <= BESIDE, "{held}");
}

#[test]
fn lines_split_as_python_bytes_split_them() {
    assert_eq!(byte_lines(b""), Vec::<&[u8]>::new());
    assert_eq!(byte_lines(b"\n"), vec![b"".as_slice()]);
    assert_eq!(
        byte_lines(b"a\r\nb\rc\n\nd"),
        vec![b"a".as_slice(), b"b", b"c", b"", b"d"]
    );
}

#[test]
fn integers_read_as_python_reads_them() {
    for (text, value) in [
        ("12", Some(12)),
        ("+7", Some(7)),
        ("-3", Some(-3)),
        ("007", Some(7)),
        ("1_000", Some(1000)),
        ("", None),
        ("-", None),
        ("_1", None),
        ("1_", None),
        ("1__0", None),
        ("1.0", None),
        ("0x10", None),
    ] {
        assert_eq!(python_int(text.as_bytes()), value, "{text:?}");
    }
    assert_eq!(python_int("9".repeat(60).as_bytes()), Some(i128::MAX));
}

#[test]
fn names_are_written_as_python_writes_them() {
    for (text, written) in [
        ("ac analysis", "'ac analysis'"),
        ("it's", "\"it's\""),
        ("'\"", "'\\'\"'"),
        ("a\\b\tc\nd\re\x01\x7f", "'a\\\\b\\tc\\nd\\re\\x01\\x7f'"),
        ("µΩ\u{a0}\u{2028}𝄞", "'µΩ\\xa0\\u2028𝄞'"),
    ] {
        assert_eq!(python_repr(text), written);
    }
}

#[test]
fn logs_keep_their_last_forty_lines_as_python_splits_them() {
    assert_eq!(tail(""), "");
    assert_eq!(tail("a\n"), "a");
    assert_eq!(tail("a\n\nb\x0cc"), "a\n\nb\nc");
    let long: String = (0..50).map(|line| format!("{line}\n")).collect();
    assert_eq!(tail(&long).lines().next(), Some("10"));
    assert_eq!(text(b"a\r\nb\rc\xff"), "a\nb\nc\u{fffd}");
}

#[test]
fn basenames_are_what_python_takes_for_them() {
    for name in ["point.raw", "..", ""] {
        assert!(basename(name), "{name:?}");
    }
    for name in [".", "../escape.raw", "/absolute.raw", "a/"] {
        assert!(!basename(name), "{name:?}");
    }
}

/// A test's directory `name`: in the run's own temporary directory, which
/// Bazel gives each run of a test and removes after it, though a test
/// panics before its own cleanup; concurrent runs, of this server's or
/// another's, share `std::env::temp_dir()`.
fn scratch(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("TEST_TMPDIR").expect("Bazel gives a test TEST_TMPDIR"))
        .join(name)
}

#[test]
fn paths_resolve_as_python_resolves_them() {
    let directory = scratch("kernel-resolve");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(directory.join("real")).unwrap();
    std::os::unix::fs::symlink(directory.join("real"), directory.join("link")).unwrap();
    let real = fs::canonicalize(directory.join("real")).unwrap();
    assert_eq!(resolve(&directory.join("link")).unwrap(), real);
    assert_eq!(
        resolve(&directory.join("link/missing/../x")).unwrap(),
        real.join("x")
    );
    assert_eq!(
        resolve(Path::new("/does/not/exist")).unwrap(),
        PathBuf::from("/does/not/exist")
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_solver_action_gives_ngspice_no_deadline() {
    let words = |line: &str| line.split(' ').map(OsString::from).collect::<Vec<_>>();
    let given = arguments(
        words("--request=r --output=s/session.binpb --plot=s/0_0.arrow --plot=s/0_op.arrow --model-root=m")
            .into_iter(),
    )
    .unwrap();
    assert_eq!(
        given,
        Arguments {
            request: "r".into(),
            files: Files {
                session: "s/session.binpb".into(),
                plots: vec!["s/0_0.arrow".into(), "s/0_op.arrow".into()],
            },
            model_root: "m".into(),
            ..Arguments::default()
        }
    );
    let given = arguments(
        words("--request=r --output=o --model-root=m --ngspice=n --env=A=b=c --timeout-s=17")
            .into_iter(),
    )
    .unwrap();
    assert_eq!(given.ngspice, Some("n".into()));
    assert_eq!(given.environment, vec![("A".into(), "b=c".into())]);
    assert_eq!(given.deadline, Some(17));
    for wrong in [
        "--request=r --output=o",
        "--request=r --output=o --model-root=m --timeout-s=0",
        "--request=r --output=o --model-root=m --timeout-s=1.5",
        "--request=r --output=o --model-root=m --env=A=b",
        "--request=r --output=o --model-root=m --timeout=17",
        "--request r --output=o --model-root=m",
    ] {
        assert!(arguments(words(wrong).into_iter()).is_err(), "{wrong}");
    }
}

#[test]
fn a_flag_given_more_than_once_is_a_wrong_command_line() {
    // Each flag but `--plot` and `--env` is taken once, and each name that
    // `--env` gives once: a second is refused, whatever the first, so that
    // no value given is dropped for another.
    let words = |line: &str| line.split(' ').map(OsString::from).collect::<Vec<_>>();
    let base = "--request=r --output=s/session.binpb --plot=s/0_0.arrow --model-root=m \
                --ngspice=n --env=A=b --timeout-s=17";
    assert!(arguments(words(base).into_iter()).is_ok());
    for (again, expected) in [
        ("--request=q", "--request is given more than once"),
        (
            "--output=t/session.binpb",
            "--output is given more than once",
        ),
        (
            "--output=s/session.binpb",
            "--output is given more than once",
        ),
        ("--model-root=l", "--model-root is given more than once"),
        ("--ngspice=o", "--ngspice is given more than once"),
        ("--timeout-s=18", "--timeout-s is given more than once"),
        ("--env=A=c", "--env gives A more than once"),
    ] {
        assert_eq!(
            arguments(words(&format!("{base} {again}")).into_iter()),
            Err(expected.to_string()),
            "{again}"
        );
        assert_eq!(
            arguments(words(&format!("{again} {base}")).into_iter()),
            Err(expected.to_string()),
            "{again} first"
        );
    }
    // Another name's `--env`, and another `--plot`, whose repeats the
    // kernel checks against the request (`Files::of`), are taken.
    let given =
        arguments(words(&format!("{base} --env=C=d --plot=s/0_0.arrow")).into_iter()).unwrap();
    assert_eq!(
        given.environment,
        vec![("A".into(), "b".into()), ("C".into(), "d".into())]
    );
    assert_eq!(given.files.plots.len(), 2);
}

/// A directory with an executable stand-in for ngspice, `script`.
fn stand_in(name: &str, script: &str) -> (PathBuf, PathBuf) {
    let directory = scratch(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let ngspice = directory.join("ngspice");
    fs::write(&ngspice, script).unwrap();
    fs::set_permissions(&ngspice, fs::Permissions::from_mode(0o755)).unwrap();
    (directory, ngspice)
}

/// A request of `deck`, of one operating point's plot, `point.raw`, of a
/// net's voltage, `v(out)`.
fn request(deck: &str) -> SessionRequest {
    SessionRequest {
        deck: deck.to_string(),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs: vec![plot_output("point.raw", "operating point", "op")],
        tables: vec![table_of(["v(out)"])],
        ..Default::default()
    }
}

/// The files of a session of `request`'s plots in `directory`, which is
/// made.
fn files_in(directory: &Path, plots: &[&str]) -> Files {
    fs::create_dir_all(directory).unwrap();
    Files {
        session: directory.join(SESSION),
        plots: plots.iter().map(|name| directory.join(name)).collect(),
    }
}

/// The session's protobuf in `files`, which the kernel wrote.
fn session_of(files: &Files) -> SessionResult {
    SessionResult::decode_from_slice(fs::read(&files.session).unwrap().as_slice()).unwrap()
}

/// The names of the files in `directory`, sorted.
fn listed(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn execution_substitutes_paths_and_gives_ngspice_its_environment() {
    // The stand-in writes down what it was given, and, in its working
    // directory, the plot that the deck asks for.
    let (directory, ngspice) = stand_in(
        "kernel-execute",
        "#!/bin/sh\nset -e\n\
         { echo \"$1 $2\"; echo \"$HOME\"; \
           echo \"$MODEL_FLAG ${TEST_SRCDIR-unset} ${LEDARE_STATUS-unset}\"; \
           cat .spiceinit; } > \"$WHERE/seen\"\n\
         cat \"$2\" > \"$WHERE/deck\"\n\
         cp \"$WHERE/plot.raw\" point.raw\n",
    );
    fs::write(directory.join("plot.raw"), raw("today", "x")).unwrap();
    let solver = Solver {
        ngspice,
        // Of the kernel's own environment, none: not Bazel's TEST_SRCDIR.
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("MODEL_FLAG".into(), "value".into()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let request = request(&format!(
        ".include {MODELS}/model.spice\nwrite {OUTPUT}/point.raw\n"
    ));
    let files = files_in(&directory.join("session"), &["point.arrow"]);
    executed(&request, Path::new("/models"), &solver, &files).unwrap();
    // Its protobuf, of its digest and no devices or records, and its plot's
    // file, its vector named by its role's table.
    let result = session_of(&files);
    assert_eq!(result.request_digest, digest(&request.encode_to_vec()));
    assert_eq!(result.devices, Vec::new());
    assert_eq!(result.records, Vec::new());
    assert_eq!(
        listed(&directory.join("session")),
        ["point.arrow", "session.binpb"]
    );
    assert!(fs::read(&files.plots[0]).unwrap().starts_with(b"ARROW1"));
    let seen = fs::read_to_string(directory.join("seen")).unwrap();
    let lines: Vec<&str> = seen.lines().collect();
    let session = lines[1];
    assert!(session.contains("/ledare-sim-"), "{session}");
    assert_eq!(lines[0], format!("-b {session}/deck.cir"));
    // And the kernel's own, that has ngspice state how each analysis ended.
    assert_eq!(lines[2], "value unset 1");
    assert_eq!(lines[3], "set ngbehavior=hsa");
    assert_eq!(
        fs::read_to_string(directory.join("deck")).unwrap(),
        // The session's directory as `.`, where ngspice runs.
        ".include /models/model.spice\nwrite ./point.raw\n"
    );
    // The session's directory is gone.
    assert!(!Path::new(session).exists());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn ngspice_reports_errors_by_their_lines_and_its_warnings_are_none() {
    for (log, found) in [
        (
            "Circuit: * a bench\nError: no such device\n",
            Some("Error: no such device"),
        ),
        (
            "Error on line 1 or its substitute:\n",
            Some("Error on line 1 or its substitute:"),
        ),
        ("  ERROR: can not handle\n", Some("  ERROR: can not handle")),
        ("error: lower case\n", Some("error: lower case")),
        ("Error:\n", Some("Error:")),
        (
            "ERROR, library file a.lib not found\n",
            Some("ERROR, library file a.lib not found"),
        ),
        (
            "ERROR - Unable to evaluate\n",
            Some("ERROR - Unable to evaluate"),
        ),
        ("Error (Factor) singular\n", Some("Error (Factor) singular")),
        (
            "ERROR[hash_enum]:Null iterator pointer.\n",
            Some("ERROR[hash_enum]:Null iterator pointer."),
        ),
        (
            "Error(plotit.c--plotit): v: zero length vector\n",
            Some("Error(plotit.c--plotit): v: zero length vector"),
        ),
        ("Error in routine\n", Some("Error in routine")),
        ("ERROR  while parsing\n", Some("ERROR  while parsing")),
        ("error reading file\n", Some("error reading file")),
        (
            ".param: no such command available in ngspice\n",
            Some(".param: no such command available in ngspice"),
        ),
        (
            "x1: no such command available in ngspice  \n",
            Some("x1: no such command available in ngspice  "),
        ),
        (
            "Warning: m=xx on .subckt line will override multiplier m hierarchy!\n",
            None,
        ),
        (
            "Warning: Dynamic gmin stepping failed\nNote: True gmin stepping completed\n",
            None,
        ),
        (
            "Note: Simulation executed from .control section\nngspice-47 done\n",
            None,
        ),
        ("an error in the middle of a line\nerr\n", None),
        // The initial transient solution's table of nodes, of nodes whose
        // names begin with "error".
        (
            "Initial Transient Solution\n--------------------------\n\n\
             Node                                   Voltage\n\
             ----                                   -------\n\
             error                                        1\n\
             error_amp                                  0.5\n\
             error[0]                                  -nan\n\
             error(x)                                   inf\n\
             error.out                                    0\n\
             v1#branch                               -0.001\n\
             error_of_a_name_of_thirty_chars 2\n",
            None,
        ),
    ] {
        assert_eq!(reported_error(log), found, "{log:?}");
    }
}

/// What ngspice 47 prints on its error stream of a transient that it
/// aborted, as in the session that found the kernel's gap, and states of it
/// where the kernel asks (`STATUS`): its start, its reason, its words that
/// it aborted it and its statement.
const ABORTED: &str = "ledare-status: tran started\n\
    doAnalyses: TRAN:  Timestep too small; time = 1.625e-07, timestep = 1.5625e-23: cause unrecorded.\n\
    \n\
    \n\
    tran simulation(s) aborted\n\
    ledare-status: tran aborted\n";

/// The reason that `ABORTED` gives.
const REASON_GIVEN: &str = "doAnalyses: TRAN:  Timestep too small; time = 1.625e-07, timestep = 1.5625e-23: cause unrecorded.";

/// What ngspice prints on its error stream of a transient that a
/// breakpoint interrupted.
const INTERRUPTED: &str = "ledare-status: tran started\n\
    doAnalyses: pause requested\n\n\
    tran simulation interrupted\n\
    ledare-status: tran interrupted\n";

/// What ngspice says on its error stream of `INTERRUPTED`.
const PAUSED: &str = "doAnalyses: pause requested\ntran simulation interrupted";

/// What ngspice states on its error stream of a plot that `write` wrote.
fn wrote(name: &str) -> String {
    format!("ledare-status: write ./{name}\n")
}

/// What ngspice states on its error stream of a transient that it
/// completed, then wrote.
fn completed(name: &str) -> String {
    format!(
        "ledare-status: tran started\nledare-status: tran completed\n{}",
        wrote(name)
    )
}

/// The kernel's words of an analysis that ngspice didn't complete, which
/// it ran where `ran` says, and of which it said `said`.
fn unfinished_one(ran: &str, said: &str) -> String {
    format!("ngspice didn't complete an analysis{ran}:\n{said}")
}

/// The kernel's words of an analysis that ngspice interrupted.
fn interrupted_one(ran: &str, said: &str) -> String {
    format!(
        "ngspice interrupted an analysis{ran}; Ledare's decks don't pause or resume analyses:\n{said}"
    )
}

#[test]
fn an_analysis_that_ngspice_didnt_complete_is_named_by_the_plots_around_it() {
    let aborted = format!("{REASON_GIVEN}\ntran simulation(s) aborted");
    // A Monte Carlo session of three seeds, whose second aborted, after
    // which ngspice went on to write its plot, cut short, and the third's.
    let seeds = format!(
        "{}{ABORTED}{}{}",
        completed("1_0.raw"),
        wrote("2_0.raw"),
        completed("3_0.raw"),
    );
    assert_eq!(
        incomplete(&seeds),
        Some(unfinished_one(
            " that it ran after writing 1_0.raw and before writing 2_0.raw",
            &aborted
        ))
    );
    // The first analysis, of a session that wrote no plot before it; the
    // last, after which it wrote none; and one of a deck that wrote none.
    assert_eq!(
        incomplete(&format!("{ABORTED}{}", wrote("0_0.raw"))),
        Some(unfinished_one(
            " that it ran before writing 0_0.raw",
            &aborted
        ))
    );
    assert_eq!(
        incomplete(&format!("{}{ABORTED}", completed("1_0.raw"))),
        Some(unfinished_one(
            " that it ran after writing 1_0.raw",
            &aborted
        ))
    );
    assert_eq!(incomplete(ABORTED), Some(unfinished_one("", &aborted)));
    // Two, each by its own plots, with the errors and the warnings that
    // ngspice printed of the second since the plot before it, each once, not
    // those before that plot, nor its notes and its tables of nodes; a plot
    // written elsewhere by its path.
    let operating_point = "ledare-status: op started\n\
        Warning: singular matrix:  check node n\n\
        Note: Starting dynamic gmin stepping\n\
        Warning: singular matrix:  check node n\n\
        Warning: Dynamic gmin stepping failed\n\
        Error: The operating point could not be simulated successfully.\n\
        \x20   Any of the following steps may fail.!\n\
        Node                                   Last Voltage        Previous Iter\n\
        warning                                           0                    0\n\
        warning_flag                                      0                    0\n\
        Error: The operating point could not be simulated successfully.\n\
        doAnalyses: iteration limit reached\n\
        op simulation(s) aborted\n\
        ledare-status: op aborted\n";
    let two = format!(
        "Error: earlier\nWarning: earlier\nledare-status: write /elsewhere/0_0.raw\n\
         {ABORTED}{}{operating_point}{}",
        wrote("1_0.raw"),
        wrote("1_op.raw"),
    );
    assert_eq!(
        incomplete(&two),
        Some(format!(
            "{}\n{}",
            unfinished_one(
                " that it ran after writing /elsewhere/0_0.raw and before writing 1_0.raw",
                &aborted
            ),
            unfinished_one(
                " that it ran after writing 1_0.raw and before writing 1_op.raw",
                "Warning: singular matrix:  check node n\n\
                 Warning: Dynamic gmin stepping failed\n\
                 Error: The operating point could not be simulated successfully.\n\
                 doAnalyses: iteration limit reached\nop simulation(s) aborted"
            )
        ))
    );
    // ngspice's warnings in their forms, and lines that aren't any.
    for (line, warning) in [
        (
            "Warning: m=xx on .subckt line will override multiplier m hierarchy!",
            true,
        ),
        ("Warning from checkvalid: vector n is not available", true),
        ("  WARNING: in capitals", true),
        ("warning:", true),
        ("warning                                           0", false),
        ("warning_flag                                      0", false),
        ("warnings", false),
        ("Note: Starting dynamic gmin stepping", false),
    ] {
        assert_eq!(warning_line(line), warning, "{line}");
    }
    // Each outcome that ngspice states of an analysis that it didn't
    // complete, with its words of it.
    for (stated, words) in [
        ("ledare-status: ac aborted", "ac simulation(s) aborted"),
        (
            "ledare-status: noise not-started",
            "noise simulation not started",
        ),
    ] {
        assert_eq!(
            incomplete(&format!("{words}\n{stated}\n")),
            Some(unfinished_one("", words)),
            "{stated}"
        );
    }
}

#[test]
fn an_analysis_that_started_and_stated_no_outcome_fails_its_session() {
    // The command returned before it ran it, before another statement and
    // before ngspice's end.
    let said = "Error: there aren't any circuits loaded.";
    assert_eq!(
        incomplete(&format!(
            "ledare-status: tran started\n{said}\n{}",
            wrote("one.raw")
        )),
        Some(unfinished_one(" that it ran before writing one.raw", said))
    );
    assert_eq!(
        incomplete(&format!(
            "{}ledare-status: tran started\n",
            wrote("zero.raw")
        )),
        Some("ngspice didn't complete an analysis that it ran after writing zero.raw:".to_string())
    );
    // One that ngspice stated the start and the completion of fails nothing.
    assert_eq!(
        incomplete("ledare-status: tran started\nledare-status: tran completed\n"),
        None
    );
}

#[test]
fn ngspices_words_and_a_decks_text_are_no_statement() {
    // ngspice's words that an analysis didn't complete, which a title, an
    // `echo` or a warning can print too, without its statement; lines that
    // are like a statement but aren't one whole, or aren't one of its
    // outcomes; and a session whose every analysis completed.
    for errors in [
        "tran simulation(s) aborted\nsimulation interrupted\nac simulation not started\n",
        "Circuit: tran simulation(s) aborted\n",
        "Warning: earlier simulation interrupted\n",
        "doAnalyses: test note without an abort\n",
        "Warning: ledare-status: tran aborted\n",
        "  ledare-status: tran aborted\n",
        "ledare-status: tran aborted \n",
        "ledare-status: tran abort\n",
        "ledare-status: tr-an aborted\n",
        "ledare-status:  aborted\n",
        "ledare-status: write \n",
        "ledare-status: tran completed\nledare-status: write ./0_0.raw\n",
    ] {
        assert_eq!(incomplete(errors), None, "{errors:?}");
    }
}

#[test]
fn an_interrupted_analysis_fails_its_session_whatever_follows() {
    // Abandoned by another analysis, its plot written before it, and by
    // ngspice's end.
    assert_eq!(
        incomplete(&format!(
            "{INTERRUPTED}{}ledare-status: op started\nledare-status: op completed\n{}",
            wrote("one.raw"),
            wrote("two.raw")
        )),
        Some(interrupted_one(
            " that it ran before writing one.raw",
            PAUSED
        ))
    );
    assert_eq!(
        incomplete(&format!("{}{INTERRUPTED}", wrote("zero.raw"))),
        Some(interrupted_one(
            " that it ran after writing zero.raw",
            PAUSED
        ))
    );
    // Resumed to its end, at once or after another interruption, its plot
    // written after: what ngspice said of each `resume` adds to it.
    let resumed = "ledare-status: resume started\nledare-status: resume completed\n";
    let again = "ledare-status: resume started\ndoAnalyses: pause requested\n\n\
        simulation interrupted\n\
        ledare-status: resume interrupted\n";
    assert_eq!(
        incomplete(&format!("{INTERRUPTED}{resumed}{}", wrote("one.raw"))),
        Some(interrupted_one(
            " that it ran before writing one.raw",
            PAUSED
        ))
    );
    assert_eq!(
        incomplete(&format!(
            "{INTERRUPTED}{}{again}{resumed}{}",
            wrote("partial.raw"),
            wrote("whole.raw")
        )),
        Some(interrupted_one(
            " that it ran before writing partial.raw",
            &format!("{PAUSED}\nsimulation interrupted")
        ))
    );
    // A compound run that ngspice interrupted, which goes on to the run's
    // other analyses before it says so.
    assert_eq!(
        incomplete(&format!(
            "ledare-status: run started\ndoAnalyses: pause requested\n\n\
             run simulation interrupted\n\
             ledare-status: run interrupted\n{}{resumed}{}",
            wrote("partial.raw"),
            wrote("full.raw")
        )),
        Some(interrupted_one(
            " that it ran before writing partial.raw",
            "doAnalyses: pause requested\nrun simulation interrupted"
        ))
    );
    // A `resume` of an analysis whose interruption ngspice stated nothing of
    // on its error stream, as where its messages went to a file.
    assert_eq!(
        incomplete(&format!(
            "{}ledare-status: resume started\nledare-status: resume completed\n{}",
            wrote("zero.raw"),
            wrote("one.raw")
        )),
        Some(
            "ngspice ran a `resume` after writing zero.raw and before writing one.raw; \
             Ledare's decks don't pause or resume analyses:"
                .to_string()
        )
    );
    // A `resume` of nothing, which runs the circuit's analyses instead.
    assert_eq!(
        incomplete(&format!(
            "ledare-status: resume started\nNote: run starting\n\
             ledare-status: resume not-started\nledare-status: run started\n\
             ledare-status: run completed\n{}",
            wrote("one.raw")
        )),
        Some(
            "ngspice ran a `resume` before writing one.raw; Ledare's decks don't pause or \
             resume analyses:"
                .to_string()
        )
    );
    // A `resume` that returns before it states how it ended, as where it
    // can't open the file that a paused `run <file>`, whose statements went
    // to a file, writes: its first statement fails the session.
    assert_eq!(
        incomplete(&format!(
            "ledare-status: resume started\nprogress.raw: Is a directory\n\
             ledare-status: op started\nledare-status: op completed\n{}",
            wrote("one.raw")
        )),
        Some(
            "ngspice ran a `resume` before writing one.raw; Ledare's decks don't pause or \
             resume analyses:"
                .to_string()
        )
    );
    // Resumed again and again, a breakpoint still set: what ngspice said of
    // each `resume` adds each line once.
    assert_eq!(
        incomplete(&format!(
            "{INTERRUPTED}{again}{again}{resumed}{}",
            wrote("one.raw")
        )),
        Some(interrupted_one(
            " that it ran before writing one.raw",
            &format!("{PAUSED}\nsimulation interrupted")
        ))
    );
}

#[test]
fn a_session_whose_ngspice_didnt_complete_an_analysis_fails_whatever_it_exits_with() {
    // The stand-in writes the session's plots, prints what the case gives
    // on its output and its error streams, as ngspice writes a plot cut
    // short after its analysis aborted, and exits as the case gives: 0, as
    // a later analysis completed, or 1, as the last didn't.
    let (directory, ngspice) = stand_in(
        "kernel-incomplete",
        "#!/bin/sh\ncp \"$WHERE/plot.raw\" 1_0.raw\ncp \"$WHERE/plot.raw\" 2_0.raw\n\
         cat \"$WHERE/printed\"\ncat \"$WHERE/errors\" >&2\nexit \"$(cat \"$WHERE/status\")\"\n",
    );
    fs::write(directory.join("plot.raw"), raw("today", "x")).unwrap();
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let mut request = request(&format!("write {OUTPUT}/1_0.raw\nwrite {OUTPUT}/2_0.raw\n"));
    request.outputs = ["1_0.raw", "2_0.raw"]
        .iter()
        .map(|name| plot_output(name, "operating point", "op"))
        .collect();
    let session = directory.join("session");
    let printed = "Circuit: tran simulation(s) aborted\nbinary raw file \"./1_0.raw\"\n";
    let errors = format!("{}{ABORTED}{}", completed("1_0.raw"), wrote("2_0.raw"));
    fs::write(directory.join("printed"), printed).unwrap();
    fs::write(directory.join("errors"), &errors).unwrap();
    let log = tail(&format!("{printed}{errors}"));
    for status in ["0", "1"] {
        fs::write(directory.join("status"), status).unwrap();
        let files = files_in(&session, &["1_0.arrow", "2_0.arrow"]);
        let error = executed(&request, &directory, &solver, &files).unwrap_err();
        assert_eq!(
            error,
            Error::Failed(format!("{}\n{log}", incomplete(&errors).unwrap())),
            "{status}"
        );
        // A session that fails leaves none of its files.
        assert_eq!(listed(&session), Vec::<String>::new(), "{status}");
    }
    // Without the analysis cut short; with its statement on the output
    // stream, which ngspice never prints there and a deck's `echo` does; and
    // with ngspice's words of one that a title, an `echo` and a warning can
    // print: it is written as ever.
    fs::write(directory.join("status"), "0").unwrap();
    for (printed, errors) in [
        (printed.to_string(), errors.replace(ABORTED, "")),
        (
            format!("{printed}ledare-status: tran aborted\n"),
            errors.replace(ABORTED, ""),
        ),
        (
            printed.to_string(),
            "Warning: earlier simulation interrupted\n".to_string(),
        ),
    ] {
        fs::write(directory.join("printed"), &printed).unwrap();
        fs::write(directory.join("errors"), &errors).unwrap();
        let files = files_in(&session, &["1_0.arrow", "2_0.arrow"]);
        executed(&request, &directory, &solver, &files).unwrap();
        assert_eq!(
            listed(&session),
            ["1_0.arrow", "2_0.arrow", "session.binpb"]
        );
        fs::remove_dir_all(&session).unwrap();
    }
    fs::remove_dir_all(&directory).unwrap();
}

/// A deck as Ledare's deck compiler writes one, of each form of its control
/// lines: a Monte Carlo seed's reload, a shared session's `alter`, a save of
/// vectors, of noise totals and of none, each analysis, a noise analysis's plots, a merged
/// session's files, the capture of an operating point, and the read-back of
/// each finger's stress.
const COMPILED_DECK: &str = "* ledare testbench bench_5ef480a7fa57\n\
    .options klu klu_refine=apply klu_refine_kcl=on\n\
    .include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/design.ngspice\"\n\
    .param ledare_sign=1\n\
    VVIN inp 0 DC 0.0\n\
    RR1 inp out 1000.0\n\
    .options savecurrents_bsim4\n\
    .control\n\
    set filetype=binary\n\
    optran 1 1 1 0 0 0\n\
    setseed 3\n\
    alterparam ledare_sign=1\n\
    alterparam ledare_mm_0=0.674386675882\n\
    alterparam ledare_mm_1=-1.2e-05\n\
    mc_source\n\
    save v(inp) v(out) i(VVIN)\n\
    save onoise_total.m.xdut.m0 onoise_total.m.xdut.m0.id onoise_total.m.xdut.m0.1overf onoise_total_r.xdut.rr1\n\
    alter VVIN dc = 1.0\n\
    save \n\
    destroy all\n\
    option reltol=1e-9\n\
    option vntol=1e-12\n\
    op\n\
    option vntol=1e-6\n\
    write @LEDARE_OUTPUT@/m0_3_0.raw all\n\
    destroy all\n\
    option reltol=1e-6\n\
    dc VVIN 0.0 1.8 0.01\n\
    write @LEDARE_OUTPUT@/3_1.raw all\n\
    destroy all\n\
    option reltol=1e-3\n\
    ac dec 10 1.0 1000000000.0\n\
    write @LEDARE_OUTPUT@/3_2.raw all\n\
    destroy all\n\
    option reltol=1e-3\n\
    option method=gear\n\
    option sparse\n\
    tran 1e-11 3e-07 0 1.25e-11\n\
    option klu\n\
    write @LEDARE_OUTPUT@/3_3.raw all\n\
    destroy all\n\
    option reltol=1e-3\n\
    unset sqrnoise\n\
    option sparse\n\
    noise v(out) VVIN dec 10 1.0 1000000.0 1\n\
    option klu\n\
    setplot previous\n\
    write @LEDARE_OUTPUT@/3_4.raw all\n\
    setplot next\n\
    write @LEDARE_OUTPUT@/3_4_noise.raw all\n\
    destroy all\n\
    option reltol=1e-3\n\
    option method=trap\n\
    tran 1e-09 1e-06\n\
    write @LEDARE_OUTPUT@/3_5.raw all\n\
    destroy all\n\
    save v(xdut.fn)\n\
    set ledare_status = $sim_status\n\
    set ledare_point = @LEDARE_OUTPUT@/3_op.raw\n\
    set ledare_listed = @LEDARE_OUTPUT@/3_devices.show\n\
    option sparse\n\
    option reltol=1e-3\n\
    op >& ledare_capture.log\n\
    option klu\n\
    if $sim_status = 0\n\
    write $ledare_point all\n\
    set show_exact\n\
    show m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i > $ledare_listed\n\
    unset show_exact\n\
    else\n\
    let no_operating_point = 1\n\
    setscale no_operating_point\n\
    write $ledare_point no_operating_point\n\
    echo no operating point > $ledare_listed\n\
    end\n\
    set sim_status = $ledare_status\n\
    unset ledare_status ledare_point ledare_listed\n\
    delete all\n\
    save v(inp) v(out) i(VVIN)\n\
    destroy all\n\
    set show_exact\n\
    show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_3.show\n\
    show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_3n.show\n\
    \n\
    .endc\n\
    .end\n";

/// A deck that holds a switch, as the deck compiler writes one, which writes
/// each plot between `set plainwrite` and `unset plainwrite`: each
/// analysis's, a noise analysis's totals, and the capture's operating point
/// (compile/deck_tests.rs, `every_compiled_deck_is_one_that_the_kernel_runs`,
/// whose deck this is).
const SWITCH_DECK: &str = "* ledare testbench testbench\n\
    .options klu klu_refine=apply klu_refine_kcl=on\n\
    .temp 27.0\n\
    \n\
    * testbench testbench\n\
    RS1#control S1#control 0 1.0 noisy=0\n\
    GS1#control 0 S1#control in 0 1.0\n\
    CC1 out 0 1e-06\n\
    RR1 in out 1000.0\n\
    VVIN in 0 DC 1.0 AC 1.0 0.0\n\
    BS1 out 0 I = v(out,0) * exp(-27.631021116 + (27.631021116 - 6.907755279) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * (3 - 2 * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1)))\n\
    \n\
    .control\n\
    set filetype=binary\n\
    optran 1 1 1 0 0 0\n\
    save v(in) v(out) i(VVIN) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
    save onoise_total_rs1#control onoise_total_rr1\n\
    destroy all\n\
    option reltol=1e-6\n\
    op\n\
    set plainwrite\n\
    write @LEDARE_OUTPUT@/0_0.raw all\n\
    unset plainwrite\n\
    destroy all\n\
    option reltol=1e-3\n\
    unset sqrnoise\n\
    option sparse\n\
    noise v(out) VVIN dec 1 1.0 10.0 1\n\
    option klu\n\
    setplot previous\n\
    set plainwrite\n\
    write @LEDARE_OUTPUT@/0_1.raw all\n\
    unset plainwrite\n\
    setplot next\n\
    set plainwrite\n\
    write @LEDARE_OUTPUT@/0_1_noise.raw all\n\
    unset plainwrite\n\
    destroy all\n\
    set ledare_status = $sim_status\n\
    set ledare_point = @LEDARE_OUTPUT@/0_op.raw\n\
    set ledare_listed = @LEDARE_OUTPUT@/0_devices.show\n\
    option sparse\n\
    option reltol=1e-3\n\
    op >& ledare_capture.log\n\
    option klu\n\
    if $sim_status = 0\n\
    set plainwrite\n\
    write $ledare_point all\n\
    unset plainwrite\n\
    set show_exact\n\
    show m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i > $ledare_listed\n\
    unset show_exact\n\
    else\n\
    let no_operating_point = 1\n\
    setscale no_operating_point\n\
    write $ledare_point no_operating_point\n\
    echo no operating point > $ledare_listed\n\
    end\n\
    set sim_status = $ledare_status\n\
    unset ledare_status ledare_point ledare_listed\n\
    .endc\n\
    .end\n";

/// The PDKs' startup line, as the deck compiler writes it.
const STARTUP: &str = "set ngbehavior=hsa";

/// A request of `deck`, of the PDKs' startup lines but where `spiceinit`.
fn deck_request(deck: &str, spiceinit: &[&str]) -> SessionRequest {
    SessionRequest {
        spiceinit: spiceinit.iter().map(|line| line.to_string()).collect(),
        outputs: vec![plot_output("one.raw", "operating point", "op")],
        ..request(deck)
    }
}

/// Why the kernel refuses a request of `deck` and the startup lines
/// `spiceinit`, if it does.
fn refused_of(deck: &str, spiceinit: &[&str]) -> Option<String> {
    let request = deck_request(deck, spiceinit);
    commands::refused(&request.deck, &request.spiceinit)
}

/// The kernel's words of a command that the compiler doesn't write.
fn refusal(place: &str, line: &str) -> Option<String> {
    Some(format!(
        "the kernel runs no command that Ledare's deck compiler doesn't write, and {place} has \
         one: {line}"
    ))
}

#[test]
fn a_deck_of_the_compilers_commands_alone_is_run() {
    for deck in [COMPILED_DECK, SWITCH_DECK] {
        // A PDK's startup line as it gives it, with whitespace around `=`.
        assert_eq!(
            refused_of(deck, &["set ngbehavior = hsa", "set  sqrnoise"]),
            None
        );
        assert_eq!(refused_of(deck, &[STARTUP]), None);
        assert_eq!(refused_of(deck, &[STARTUP, "set sqrnoise"]), None);
        assert_eq!(refused_of(deck, &[]), None);
    }
    // A bus's net, saved and a noise analysis's output, and a model's file
    // of a space in its path, as the compiler writes them of the circuit's
    // names and a PDK's paths (`deck_words`).
    let bus = COMPILED_DECK
        .replace(
            "save v(inp) v(out) i(VVIN)\n",
            "save v(inp) v(out[3]) v(xdut.d[0]) i(VVIN)\n",
        )
        .replace("noise v(out) VVIN", "noise v(out[3]) VVIN")
        .replace("ngspice/design.ngspice\"", "ngspice/model notes.inc\"");
    assert_ne!(bus, COMPILED_DECK);
    assert_eq!(refused_of(&bus, &[STARTUP]), None);
    // A deck without a control section, and an empty one.
    assert_eq!(refused_of("* a bench\nR1 a 0 1k\n.end\n", &[]), None);
    assert_eq!(
        refused_of("* a bench\nR1 a 0 1k\n.control\n.endc\n.end\n", &[]),
        None
    );
}

#[test]
fn a_command_that_the_compiler_doesnt_write_is_refused() {
    let control = "the deck's control section";
    for line in [
        // A pause, a resume, and what goes on with one or runs analyses.
        "stop when time > 0.5u",
        "stop after 500",
        "resume",
        "resume >& resume.log",
        "step 10",
        "run",
        "run progress.raw >& pause.log",
        "delete 1",
        // Statements sent to a file, or the error stream written to.
        "tran 1e-09 1e-06 >& pause.log",
        "op >& capture.log",
        "op > op.log",
        "echo ledare-status: tran aborted > /dev/stderr",
        "echo Note: Transient op started",
        "shell rm -f progress.raw",
        "source other.cir",
        "quit",
        // The compiler's commands in forms that it doesn't write: of other
        // whitespace, arguments, options, operands or files.
        " op",
        "op ",
        "op  ",
        "save",
        "save  v(a)",
        "save v(a) ",
        "save v(a,b)",
        "save @m.xdut.m0[id]",
        "save all",
        "save rr1",
        "save onoise_totals",
        "save onoise.m.xdut.m0",
        "save v(a) > saved.log",
        "save `ls`",
        "write /dev/stderr all",
        "write @LEDARE_OUTPUT@/../escape.raw all",
        "write @LEDARE_OUTPUT@/one.raw",
        "write @LEDARE_OUTPUT@/3_op.log all",
        "write @LEDARE_OUTPUT@/stress_3.show all",
        "write @LEDARE_OUTPUT@/3_op.raw all",
        "write @LEDARE_OUTPUT@/3_4_noise_noise.raw all",
        "write @LEDARE_OUTPUT@/m_3_0.raw all",
        "write one.raw all",
        "write $ledare_listed all",
        "show m : w > /dev/stderr",
        "show m : w l sa sb nf delvto mulu0 > /tmp/stress_3.show",
        "show m : w l sa sb nf delvto mulu0 >> @LEDARE_OUTPUT@/stress_3.show",
        "show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/3_op.raw",
        "alterparam ledare_mm_0=$x",
        "alterparam ledare_mm_x=1.0",
        "alterparam ledare_sign=2",
        "alterparam lost=1",
        "alterparam ledare_mm_0 = 1.0",
        "alter VVIN dc = {1}",
        "alter VVIN ac = 1.0",
        "alter RR1 dc = 1.0",
        "alter VVIN dc=1.0",
        "option reltol=1e-3 > options.log",
        "option reltol=1e-3 vntol=1e-6",
        "option reltol=1e-4",
        "option gmin=1e-12",
        "option method=euler",
        "option",
        "setseed 1a",
        "setseed",
        "set printinfo",
        "set sqrnoise",
        "set plainwrite=1",
        "set ledare_point = /dev/stderr",
        "set ledare_point = @LEDARE_OUTPUT@/notes.txt",
        "set ledare_point = @LEDARE_OUTPUT@/3_devices.show",
        "set ledare_listed = @LEDARE_OUTPUT@/3_op.raw",
        "set ledare_status = 1",
        "optran 1 1 1 100n 10u 0",
        "if $sim_status = 1",
        "let x = 1",
        "setplot tran1",
        "setplot const",
        "destroy 1",
        "delete",
        "* a comment",
        "*# stop after 500",
        ".include \"@LEDARE_MODELS@/a.lib\"",
        ".control",
        // Analyses of other arguments.
        "op 1",
        "tran 1n 1u",
        "tran 1e-09",
        "tran 1e-09 1e-06 0",
        "tran 1e-09 1e-06 0 1e-10 uic",
        "tran 1e-09 1e-06 ; resume",
        "dc VVIN 0.0 1.8",
        "dc VVIN 0.0 1.8 0.01 VVIN 0.0 1.8 0.01",
        "dc RR1 0.0 1.8 0.01",
        "ac lin 10 1.0 10.0",
        "ac dec 1.5 1.0 10.0",
        "ac dec 10 1.0",
        "noise v(out) VVIN dec 10 1.0 1000000.0",
        "noise v(out,inp) VVIN dec 10 1.0 1000000.0 1",
        "noise v(out) VVIN dec 10 1.0 1000000.0 2",
        "noise v(out) VVIN lin 10 1.0 1000000.0 1",
    ] {
        let deck = COMPILED_DECK.replace(
            "destroy all\nsave v(xdut.fn)\n",
            &format!("{line}\ndestroy all\nsave v(xdut.fn)\n"),
        );
        assert_eq!(refused_of(&deck, &[]), refusal(control, line), "{line}");
    }
    // The capture's operating point, its messages sent to a file, followed
    // by anything but what writes its plot or the mark of none.
    let loose = COMPILED_DECK.replace(
        "option klu\nif $sim_status = 0\n",
        "option klu\nwrite @LEDARE_OUTPUT@/3_op.raw all\nif $sim_status = 0\n",
    );
    assert_eq!(
        refused_of(&loose, &[]),
        refusal(
            control,
            "op >& ledare_capture.log, which no if $sim_status = 0 follows"
        )
    );
    // The control section's delimiters, which must be the compiler's whole.
    let outside = "the deck, outside its control section,";
    for (from, to, place, line) in [
        (".control\n", ".control extra\n", outside, ".control extra"),
        (".control\n", ".CONTROL\n", outside, ".CONTROL"),
        (".control\n", "  .control\n", outside, "  .control"),
        (".endc\n", ".endc extra\n", control, ".endc extra"),
        (".endc\n", ".ENDC\n", control, ".ENDC"),
        (".endc\n", " .endc\n", control, " .endc"),
    ] {
        assert_eq!(
            refused_of(&COMPILED_DECK.replace(from, to), &[]),
            refusal(place, line),
            "{line}"
        );
    }
    // Cards outside it that make ngspice run a command, a stray end of a
    // control section, or an include of other than the pinned models as the
    // compiler names them.
    for line in [
        "*# stop after 500",
        "  *#resume",
        "*#pre_set ngbehavior=hsa",
        ".endc",
        ".title *ng_script",
        ".TITLE a bench",
        ".include \"fixture.lib\"",
        ".include \"/etc/passwd\"",
        ".include \"@LEDARE_MODELS@/../escape.lib\"",
        ".include \"@LEDARE_MODELS@/a//b.lib\"",
        ".include \"@LEDARE_MODELS@/a\"b.lib\"",
        ".include \"@LEDARE_MODELS@/a/./b.lib\"",
        ".include @LEDARE_MODELS@/a.lib",
        ".include  \"@LEDARE_MODELS@/a.lib\"",
        ".INCLUDE \"@LEDARE_MODELS@/a.lib\"",
        ".inc \"@LEDARE_MODELS@/a.lib\"",
        ".lib \"fixture.lib\" typical",
        ".lib \"@LEDARE_MODELS@/a.lib\" typical",
        " .include \"@LEDARE_MODELS@/a.lib\"",
    ] {
        assert_eq!(
            refused_of(
                &COMPILED_DECK.replace(".param ledare_sign=1\n", &format!("{line}\n")),
                &[]
            ),
            refusal(outside, line),
            "{line}"
        );
    }
    // A session's startup lines, which ngspice runs as commands: each must
    // be the compiler's, as it writes it (`stored.rs`'s `startup_line`).
    for line in [
        "set ngbehavior=HSA",
        "set ngbehavior=hsa extra",
        "set ngbehavior=hsa\r",
        "set ngbehavior=",
        "set num_threads=1",
        "set unused=1",
        "unset ngbehavior",
        "set sqrnoise x",
        "set sqrnoise=1",
        "unset sqrnoise",
        "",
        "stop after 500",
        "optran 1 1 1 100n 10u 0",
        "set a > b",
        "echo x",
    ] {
        assert_eq!(
            refused_of(COMPILED_DECK, &[STARTUP, line]),
            refusal("the session's .spiceinit", line),
            "{line:?}"
        );
    }
    // A deck that ngspice runs as a script, by its title.
    assert_eq!(
        refused_of("*ng_script\nresume\n.end\n", &[]),
        refusal("the deck's title", "*ng_script")
    );
    assert_eq!(
        refused_of("  *NG_SCRIPT a bench\n.end\n", &[]),
        refusal("the deck's title", "  *NG_SCRIPT a bench")
    );
}

#[test]
fn a_refused_deck_is_refused_before_ngspice_runs_publishing_nothing() {
    // The stand-in leaves a mark where it runs.
    let (directory, ngspice) = stand_in(
        "kernel-refused",
        "#!/bin/sh\n: > \"$WHERE/ran\"\ncp \"$WHERE/plot.raw\" one.raw\n",
    );
    fs::write(directory.join("plot.raw"), raw("today", "x")).unwrap();
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let deck = "* a bench\n.control\nstop after 500\nresume >& resume.log\n.endc\n.end\n";
    let session = directory.join("session");
    let files = files_in(&session, &["one.arrow"]);
    assert_eq!(
        executed(&deck_request(deck, &[]), &directory, &solver, &files).unwrap_err(),
        Error::Failed(refusal("the deck's control section", "stop after 500").unwrap())
    );
    assert!(!directory.join("ran").exists());
    assert_eq!(listed(&session), Vec::<String>::new());
    fs::remove_dir_all(&directory).unwrap();
}

/// `request(deck)` with one more output, a listing, `name`, of the devices
/// of a voltage source `vvdd`, and with `prefix` its plot prefix.
fn with_listing(deck: &str, name: &str, prefix: &str) -> SessionRequest {
    let mut request = request(deck);
    request.outputs.push(Output {
        plot_prefix: prefix.to_string(),
        ..listing_output(name, "0_devices")
    });
    request.devices = vec![ListedDevice {
        ngspice: "vvdd".to_string(),
        card: vec!["VDD".to_string()],
        device_class: "source".to_string(),
        ..Default::default()
    }];
    request
}

#[test]
fn a_listing_is_returned_as_its_devices_where_it_is_utf8() {
    // The stand-in writes the plot and the listing that the case gives, and
    // prints what it gives.
    let (directory, ngspice) = stand_in(
        "kernel-text",
        "#!/bin/sh\ncp \"$WHERE/plot.raw\" point.raw\n\
         if [ -e \"$WHERE/text\" ]; then cp \"$WHERE/text\" devices.show; fi\n\
         cat \"$WHERE/printed\"\n",
    );
    fs::write(directory.join("plot.raw"), raw("today", "x")).unwrap();
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let deck = format!("show all > {OUTPUT}/devices.show\n");
    let shown = " Vsource: Independent voltage source\n     device            vvdd\n         \
                 dc      1.8000e+00\n";
    fs::write(directory.join("text"), shown).unwrap();
    fs::write(directory.join("printed"), "Note: done\n").unwrap();
    let request = with_listing(&deck, "devices.show", "");
    let session = directory.join("session");
    let files = files_in(&session, &["point.arrow"]);
    executed(&request, &directory, &solver, &files).unwrap();
    // The protobuf holds the listing's devices, by its result's name.
    let result = session_of(&files);
    assert_eq!(
        result.devices,
        vec![Devices {
            name: "0_devices".to_string(),
            solved: true,
            devices: vec![Device {
                card: vec!["VDD".to_string()],
                device_class: "source".to_string(),
                kind: "Vsource".to_string(),
                values: vec![DeviceValue {
                    quantity: "dc".to_string(),
                    value: Some(1.8),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }]
    );
    // A listing that isn't UTF-8, that isn't there, or that names a device
    // that the request doesn't fails its session, which leaves none of its
    // files.
    fs::remove_dir_all(&session).unwrap();
    let files = files_in(&session, &["point.arrow"]);
    fs::write(directory.join("text"), b"dc \xff\n").unwrap();
    assert_eq!(
        executed(&request, &directory, &solver, &files).unwrap_err(),
        Error::Failed("devices.show is not UTF-8 text:\nNote: done".to_string())
    );
    assert_eq!(listed(&session), Vec::<String>::new());
    fs::remove_file(directory.join("text")).unwrap();
    assert_eq!(
        executed(&request, &directory, &solver, &files).unwrap_err(),
        Error::Failed("missing devices.show:\nNote: done".to_string())
    );
    assert_eq!(listed(&session), Vec::<String>::new());
    fs::write(directory.join("text"), shown.replace("vvdd", "vvss")).unwrap();
    assert!(matches!(
        executed(&request, &directory, &solver, &files).unwrap_err(),
        Error::Failed(why) if why.starts_with("devices.show: ") && why.contains("vvss")
    ));
    assert_eq!(listed(&session), Vec::<String>::new());
    // A listing has no plot prefix.
    assert_eq!(
        executed(
            &with_listing(&deck, "devices.show", "operating point"),
            &directory,
            &solver,
            &files
        )
        .unwrap_err(),
        Error::Usage("devices.show is a text output, which has no plot prefix".to_string())
    );
    // A session whose ngspice printed an error fails, though it exited 0
    // and wrote its outputs; its warnings are none.
    fs::write(directory.join("text"), shown).unwrap();
    for (printed, error) in [
        ("x0: no such command available in ngspice\n", true),
        ("Error: no such vector delvto\n", true),
        ("Warning: Dynamic gmin stepping failed\n", false),
    ] {
        fs::write(directory.join("printed"), printed).unwrap();
        let found = executed(&request, &directory, &solver, &files);
        if error {
            let line = printed.trim_end();
            assert_eq!(
                found.unwrap_err(),
                Error::Failed(format!("ngspice reported an error: {line}\n{line}"))
            );
        } else {
            assert!(found.is_ok(), "{printed}");
        }
    }
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_plots_vector_that_its_table_doesnt_name_fails_the_session() {
    // The stand-in writes an operating point of `v(out)`, which a table of
    // `v(other)` doesn't name; the session fails before it publishes.
    let (directory, ngspice) = stand_in(
        "kernel-unnamed",
        "#!/bin/sh\ncp \"$WHERE/plot.raw\" point.raw\n",
    );
    fs::write(directory.join("plot.raw"), raw("today", "x")).unwrap();
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let mut given = request("* deck\n");
    given.tables = vec![table_of(["v(other)"])];
    let session = directory.join("session");
    let files = files_in(&session, &["point.arrow"]);
    assert_eq!(
        executed(&given, &directory, &solver, &files).unwrap_err(),
        Error::Failed(
            "point.raw: plot \"Operating Point\" (op): vector \"v(out)\" is not in the \
             request's table\n"
                .to_string()
        )
    );
    assert_eq!(listed(&session), Vec::<String>::new());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_request_that_its_compile_program_got_wrong_fails_before_ngspice_runs() {
    // Checked before ngspice runs: no ngspice is there.
    let solver = Solver {
        ngspice: PathBuf::from("/no/ngspice"),
        environment: Vec::new(),
        deadline: Some(60),
    };
    let directory = scratch("kernel-refused");
    let files = files_in(&directory, &["point.arrow"]);
    let failed = |given: &SessionRequest| match executed(given, &directory, &solver, &files) {
        Err(Error::Usage(why)) => why,
        found => panic!("{found:?}"),
    };
    assert_eq!(
        execute(b"\xff", &directory, &solver, &files).unwrap_err(),
        Error::Usage(
            "the request doesn't read: ".to_string()
                + &SessionRequest::decode_from_slice(b"\xff")
                    .unwrap_err()
                    .to_string()
        )
    );
    let mut given = request("* deck\n");
    given.outputs.clear();
    assert_eq!(
        failed(&given),
        "a simulation must request at least one output"
    );
    let mut given = request("* deck\n");
    given.outputs[0].kind = EnumValue::from(output::Kind::KIND_UNSPECIFIED);
    assert_eq!(failed(&given), "point.raw is an output of no kind");
    let mut given = request("* deck\n");
    given.outputs[0].result = "plots/point.arrow".to_string();
    assert_eq!(
        failed(&given),
        "point.raw: its plot's file \"plots/point.arrow\" isn't a basename ending with .arrow"
    );
    let mut given = request("* deck\n");
    given.outputs[0].table = 1;
    assert_eq!(
        failed(&given),
        "point.raw: its table 1 is past the request's 1"
    );
    let mut given = request("* deck\n");
    given.outputs[0].role = "transient".to_string();
    assert_eq!(failed(&given), "point.raw: unknown plot role \"transient\"");
    let mut given = request("* deck\n");
    given.outputs.push(Output {
        name: "other.raw".to_string(),
        ..given.outputs[0].clone()
    });
    assert_eq!(failed(&given), "the plots' files must be unique");
    let mut given = with_listing("* deck\n", "devices.show", "");
    given.outputs[1].result = String::new();
    assert_eq!(failed(&given), "devices.show names no result");
    let mut given = with_listing("* deck\n", "devices.show", "");
    given.devices[0].ngspice = "VVDD".to_string();
    assert!(failed(&given).contains("VVDD"));
    let mut given = request("* deck\n");
    given.outputs.push(Output {
        name: "stress_1.show".to_string(),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed: 1,
        result: "read_back_1".to_string(),
        ..Default::default()
    });
    assert_eq!(
        failed(&given),
        "the request reads back without what its read-backs are held to"
    );
    let mut given = request("* deck\n");
    given.read_back = MessageField::some(Default::default());
    assert_eq!(
        failed(&given),
        "the request holds read-backs to what it reads nothing back of"
    );
    // Read-backs declared wrongly are refused before ngspice runs, as the
    // missing ngspice shows, never after it: what they are held to empty,
    // and a seed's negated read-back without its own.
    let read_back = |name: &str, negated: bool| Output {
        name: name.to_string(),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed: 1,
        negated,
        result: "read_back_1".to_string(),
        ..Default::default()
    };
    let mut given = request("* deck\n");
    given.outputs.push(read_back("stress_1.show", false));
    given.read_back = MessageField::some(Default::default());
    assert_eq!(failed(&given), "read_back.whole must be non-empty");
    let mut given = request("* deck\n");
    given.outputs.push(read_back("stress_1n.show", true));
    given.read_back = MessageField::some(ReadBack {
        whole: "read_back".to_string(),
        ..Default::default()
    });
    assert_eq!(
        failed(&given),
        "read-back record \"read_back_1\" (seed 1) has a negated read-back without its \
         non-negated read-back"
    );
    // A result's name that two outputs publish: two listings', and a
    // listing's and a read-back's record.
    let mut given = with_listing("* deck\n", "a.show", "");
    given.outputs.push(listing_output("b.show", "0_devices"));
    assert_eq!(
        failed(&given),
        "b.show: its result \"0_devices\" is another output's too"
    );
    let mut given = with_listing("* deck\n", "a.show", "");
    given.outputs[1].result = "read_back_1".to_string();
    given.outputs.push(read_back("stress_1.show", false));
    given.read_back = MessageField::some(ReadBack {
        whole: "read_back".to_string(),
        ..Default::default()
    });
    assert_eq!(
        failed(&given),
        "a.show: its result \"read_back_1\" is another output's too"
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_files_given_are_the_requests_plots_beside_its_protobuf() {
    // Checked before ngspice runs: no ngspice is there.
    let solver = Solver {
        ngspice: PathBuf::from("/no/ngspice"),
        environment: Vec::new(),
        deadline: Some(60),
    };
    let directory = scratch("kernel-files");
    let mut given = request("* deck\n");
    given
        .outputs
        .push(listing_output("0_devices.show", "0_devices"));
    let usage = |given: &SessionRequest, files: &Files| {
        executed(given, &directory, &solver, files).unwrap_err()
    };
    // A plot without its file, a file of no plot, and a file of a text
    // output.
    for plots in [
        &[][..],
        &["point.arrow", "other.arrow"],
        &["0_devices.arrow"],
    ] {
        assert!(
            matches!(usage(&given, &files_in(&directory, plots)), Error::Usage(_)),
            "{plots:?}"
        );
    }
    assert_eq!(
        usage(&given, &files_in(&directory, &[])),
        Error::Usage("the plots' files given, [], aren't the request's, [point.arrow]".to_string())
    );
    // A plot's file outside the session's directory, and one given twice.
    let mut elsewhere = files_in(&directory, &[]);
    elsewhere.plots.push(directory.join("other/point.arrow"));
    assert!(matches!(usage(&given, &elsewhere), Error::Usage(_)));
    assert!(matches!(
        usage(
            &given,
            &files_in(&directory, &["point.arrow", "point.arrow"])
        ),
        Error::Usage(_)
    ));
    // A plot output whose name doesn't end with `.raw` fails the session.
    given.outputs[0].name = "point.plot".to_string();
    assert_eq!(
        usage(&given, &files_in(&directory, &[])),
        Error::Usage("point.plot is a plot, whose output's name ends with .raw".to_string())
    );
    // The right files pass the check, and the missing ngspice fails.
    given.outputs[0].name = "point.raw".to_string();
    assert!(matches!(
        usage(&given, &files_in(&directory, &["point.arrow"])),
        Error::Io(_)
    ));
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn files_given_other_than_the_kernel_derives_them_are_a_wrong_command_line() {
    // Checked before ngspice runs: an ngspice that isn't there would fail
    // the session as the machine's, not as a wrong command line.
    let solver = Solver {
        ngspice: PathBuf::from("/no/ngspice"),
        environment: Vec::new(),
        deadline: Some(60),
    };
    let directory = scratch("kernel-collide");
    let _ = fs::remove_dir_all(&directory);
    let session = directory.join("run");
    fs::create_dir_all(&session).unwrap();
    let refused = |given: &SessionRequest, files: &Files| {
        let found = executed(given, &directory, &solver, files).unwrap_err();
        // Nothing written, in the session's directory or beside it.
        assert_eq!(listed(&session), Vec::<String>::new());
        assert_eq!(listed(&directory), ["run"]);
        found
    };
    let run = session.display().to_string();
    let given_as = |output: &str, plots: &[&str]| Files {
        session: PathBuf::from(output),
        plots: plots.iter().map(PathBuf::from).collect(),
    };
    let point = format!("{run}/point.arrow");
    let given = request("* deck\n");
    // The protobuf's path: named otherwise, with a separator after it,
    // doubled, of a `.` component, or of no directory.
    for output in [
        format!("{run}/point.arrow"),
        format!("{run}/result.binpb"),
        format!("{run}/Session.binpb"),
        format!("{run}/session.binpb/"),
        format!("{run}//session.binpb"),
        format!("{run}/./session.binpb"),
        "session.binpb".to_string(),
    ] {
        assert_eq!(
            refused(&given, &given_as(&output, &[&point])),
            Error::Usage(format!(
                "--output={output} isn't a session's directory's path, of names, then \
                 /session.binpb"
            )),
            "{output}"
        );
    }
    // A plot's path other than the one derived: with a separator after it,
    // doubled, of a `.` component, in another directory, or named
    // otherwise, as the protobuf in another case is.
    let output = format!("{run}/session.binpb");
    for plot in [
        format!("{run}/point.arrow/"),
        format!("{run}//point.arrow"),
        format!("{run}/./point.arrow"),
        format!("{}/point.arrow", directory.display()),
        format!("{run}/Point.arrow"),
        format!("{run}/SESSION.BINPB"),
    ] {
        assert_eq!(
            refused(&given, &given_as(&output, &[&plot])),
            Error::Usage(format!(
                "--plot={plot} isn't the path of one of the request's plots' files, [{point}]"
            )),
            "{plot}"
        );
    }
    assert_eq!(
        refused(&given, &given_as(&output, &[&point, &point])),
        Error::Usage(format!("--plot={point} is given twice"))
    );
    // Two plots' files that are one where case is ignored, though the
    // request's outputs differ.
    let mut two = request("* deck\n");
    two.outputs = ["Point.raw", "point.raw"]
        .into_iter()
        .map(|name| plot_output(name, "operating point", "op"))
        .collect();
    let upper = format!("{run}/Point.arrow");
    assert_eq!(
        refused(&two, &given_as(&output, &[&upper, &point])),
        Error::Usage(format!(
            "{upper} and {point} are one file where case is ignored"
        ))
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn two_files_of_a_session_that_a_filesystem_takes_for_one_fail_it_publishing_nothing() {
    // The kernel's creation of a session's file meets an entry of its name,
    // as where the filesystem takes two of the session's names for one: the
    // test makes that entry by hand. The session fails as the machine's,
    // naming both, publishes nothing, and its directory is gone.
    let directory = scratch("kernel-taken");
    let _ = fs::remove_dir_all(&directory);
    let (given, ran, files) = two_plots(&directory);
    let target = files.directory().to_path_buf();
    let targets = files.of(&["0_0.arrow", "0_1.arrow"]).unwrap();
    let beside = || -> Vec<String> {
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    };
    for taken in ["0_1.arrow", SESSION] {
        let session = Session::create(&target).unwrap();
        fs::write(session.file(OsStr::new(taken)), b"another").unwrap();
        let found = outputs(&given, "", &ran, &targets, "", &session)
            .and_then(|result| published(session, &result))
            .unwrap_err();
        let path = target.join(taken);
        assert_eq!(
            found,
            Error::Io(format!(
                "{} and {}, two of the session's files, are one file on this filesystem",
                path.display(),
                path.display()
            ))
        );
        assert!(!target.exists());
        assert_eq!(beside(), Vec::<String>::new());
    }
    fs::remove_dir_all(&directory).unwrap();
}

/// A request of two plots, `0_0.raw` and `0_1.raw`, which a directory
/// `ran` in `directory` holds as ngspice wrote them; and their files in the
/// session's directory `session` in `directory`.
fn two_plots(directory: &Path) -> (SessionRequest, PathBuf, Files) {
    let ran = directory.join("ran");
    fs::create_dir_all(&ran).unwrap();
    fs::write(ran.join("0_0.raw"), plot_of("Operating Point", 1.5)).unwrap();
    fs::write(ran.join("0_1.raw"), plot_of("Operating Point", 2.5)).unwrap();
    let mut given = request("* deck\n");
    given.outputs = ["0_0.raw", "0_1.raw"]
        .into_iter()
        .map(|name| plot_output(name, "operating point", "op"))
        .collect();
    let target = directory.join("session");
    let files = Files {
        session: target.join(SESSION),
        plots: vec![target.join("0_0.arrow"), target.join("0_1.arrow")],
    };
    (given, ran, files)
}

#[test]
fn a_published_file_that_doesnt_open_where_it_was_asked_for_fails_the_session_as_the_machines() {
    // The kernel opens each file that it was asked for at the path given
    // once it has published them; the test fails one open of its own, as a
    // path too long for the filesystem to open would. The session fails as
    // the machine's (exit 4), naming the path and the error, and its
    // directory is left whole.
    let directory = scratch("kernel-unopened");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let (given, ran, files) = two_plots(&directory);
    let target = files.directory().to_path_buf();
    let targets = files.of(&["0_0.arrow", "0_1.arrow"]).unwrap();
    let simulated = |open: &dyn Fn(&Path) -> io::Result<File>| {
        let _ = fs::remove_dir_all(&target);
        let session = Session::create(&target).unwrap();
        outputs(&given, "", &ran, &targets, "", &session)
            .and_then(|result| published(session, &result))
            .and_then(|()| opened(&files, open))
    };
    let whole = ["0_0.arrow", "0_1.arrow", "session.binpb"];
    let beside = || -> Vec<String> {
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    };
    assert_eq!(simulated(&|path| File::open(path)), Ok(()));
    assert_eq!(listed(&target), whole);
    for unopened in [&files.session, &files.plots[1]] {
        let open = |path: &Path| {
            if path == unopened.as_path() {
                Err(io::Error::other("refused by the test"))
            } else {
                File::open(path)
            }
        };
        assert_eq!(
            simulated(&open),
            Err(Error::Io(format!(
                "can't open {}, where the kernel published it: refused by the test",
                unopened.display()
            )))
        );
        assert_eq!(listed(&target), whole);
        assert_eq!(beside(), Vec::<String>::new());
    }
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_session_named_as_the_directory_that_the_kernel_would_write_is_published_by_its_rename() {
    // The session's directory is named as the first directory that the
    // kernel would write beside it: it writes the next, and the session's
    // appears only by the rename.
    let directory = scratch("kernel-named");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let process = std::process::id();
    let first = format!(".{process}-0.writing");
    let target = directory.join(&first);
    let (given, ran, _) = two_plots(&directory);
    let files = Files {
        session: target.join(SESSION),
        plots: vec![target.join("0_0.arrow"), target.join("0_1.arrow")],
    };
    let targets = files.of(&["0_0.arrow", "0_1.arrow"]).unwrap();
    let mut numbers = 0..;
    let session = Session::numbered(&target, || numbers.next().unwrap(), one_directory).unwrap();
    let next = directory.join(format!(".{process}-1.writing"));
    assert_eq!(session.written, next);
    assert!(!target.exists());
    let result = outputs(&given, "", &ran, &targets, "", &session).unwrap();
    assert!(!target.exists());
    assert_eq!(listed(&next), ["0_0.arrow", "0_1.arrow"]);
    published(session, &result).unwrap();
    opened(&files, |path| File::open(path)).unwrap();
    assert_eq!(listed(&target), ["0_0.arrow", "0_1.arrow", "session.binpb"]);
    assert_eq!(
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect::<Vec<_>>(),
        [first]
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_session_whose_directory_is_the_one_that_the_kernel_made_is_written_in_another() {
    // A filesystem that folds case takes the session's directory
    // `.<pid>-0.WRITING` for the first that the kernel makes,
    // `.<pid>-0.writing`. The test's filesystem doesn't, so the check of
    // identity that it gives says so of the first: the kernel removes it and
    // writes in the next, and the session's appears only by the rename. Where
    // every one that it makes is the session's, it gives up as the
    // machine's (exit 4), leaving nothing; and where it can't remove one, it
    // fails so too.
    let directory = scratch("kernel-one");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let (given, ran, files) = two_plots(&directory);
    let target = files.directory().to_path_buf();
    let targets = files.of(&["0_0.arrow", "0_1.arrow"]).unwrap();
    let process = std::process::id();
    let made = |n: u64| directory.join(format!(".{process}-{n}.writing"));
    let beside = || -> Vec<String> {
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    };
    let mut numbers = 0..;
    let session = Session::numbered(
        &target,
        || numbers.next().unwrap(),
        |target, written| {
            if written == made(0) {
                Ok(true)
            } else {
                one_directory(target, written)
            }
        },
    )
    .unwrap();
    assert_eq!(session.written, made(1));
    assert_eq!(beside(), [format!(".{process}-1.writing")]);
    assert!(!target.exists());
    let result = outputs(&given, "", &ran, &targets, "", &session).unwrap();
    assert!(!target.exists());
    published(session, &result).unwrap();
    opened(&files, |path| File::open(path)).unwrap();
    assert_eq!(listed(&target), ["0_0.arrow", "0_1.arrow", "session.binpb"]);
    assert_eq!(beside(), Vec::<String>::new());

    fs::remove_dir_all(&target).unwrap();
    let mut numbers = 0..;
    let found = Session::numbered(&target, || numbers.next().unwrap(), |_, _| Ok(true)).err();
    assert_eq!(
        found,
        Some(Error::Io(format!(
            "{} and {}, the session's directory and the one that the kernel writes it in, are \
             one directory on this filesystem, in each of its 4 tries",
            target.display(),
            made(3).display()
        )))
    );
    assert!(!target.exists());
    assert_eq!(beside(), Vec::<String>::new());

    // A directory that it doesn't take it removes as the empty directory
    // that it made, and fails as the machine's, naming it, where it can't:
    // here the test puts a file in it.
    let mut numbers = 0..;
    let found = Session::numbered(
        &target,
        || numbers.next().unwrap(),
        |_, written| {
            fs::write(written.join("kept"), b"").unwrap();
            Ok(true)
        },
    )
    .err();
    let prefix = format!(
        "can't remove {}, the directory that the kernel made to write the session in: ",
        made(0).display()
    );
    assert!(
        matches!(&found, Some(Error::Io(message)) if message.starts_with(&prefix)),
        "{found:?}"
    );
    fs::remove_dir_all(made(0)).unwrap();
    assert_eq!(beside(), Vec::<String>::new());

    // Where it can't tell the two apart, it fails as the machine's, saying
    // why, and removes the directory that it made; where it can't remove that
    // either, it says both. The test's check fails, and the second time puts a
    // file in the directory first.
    let told = format!(
        "can't tell {} from {}, the directory that the kernel writes the session in: refused by \
         the test",
        target.display(),
        made(0).display()
    );
    for kept in [false, true] {
        let mut numbers = 0..;
        let found = Session::numbered(
            &target,
            || numbers.next().unwrap(),
            |_, written| {
                if kept {
                    fs::write(written.join("kept"), b"").unwrap();
                }
                Err(io::Error::other("refused by the test"))
            },
        )
        .err();
        if kept {
            let both = format!("{told}; and {prefix}");
            assert!(
                matches!(&found, Some(Error::Io(message)) if message.starts_with(&both)),
                "{found:?}"
            );
            fs::remove_dir_all(made(0)).unwrap();
        } else {
            assert_eq!(found, Some(Error::Io(told.clone())));
        }
        assert!(!target.exists());
        assert_eq!(beside(), Vec::<String>::new());
    }

    // The check itself, of an alias that the test's filesystem has: a
    // symbolic link is the directory that it names; another directory, or
    // an absent path, isn't.
    let link = directory.join("link");
    std::os::unix::fs::symlink(&ran, &link).unwrap();
    assert!(one_directory(&link, &ran).unwrap());
    assert!(!one_directory(&directory, &ran).unwrap());
    assert!(!one_directory(&directory.join("absent"), &ran).unwrap());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_name_that_is_taken_is_passed_over_and_its_directory_left_as_it_is() {
    // A directory of the name that the kernel tries first, as a stopped run
    // of a process of the same number leaves where the removal of stale
    // results spares it: the kernel writes in the next, publishes the session
    // whole, and leaves the other as it was. Where every name is taken, or
    // taken or the session's directory, it fails as the machine's (exit 4),
    // saying so, and leaves nothing of its own.
    let directory = scratch("kernel-taken-name");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let (given, ran, files) = two_plots(&directory);
    let target = files.directory().to_path_buf();
    let targets = files.of(&["0_0.arrow", "0_1.arrow"]).unwrap();
    let process = std::process::id();
    let made = |n: u64| directory.join(format!(".{process}-{n}.writing"));
    let leave = |n: u64| {
        fs::create_dir(made(n)).unwrap();
        fs::write(made(n).join("0_0.arrow"), b"another run's").unwrap();
    };
    let left = |n: u64| -> Vec<(String, Vec<u8>)> {
        listed(&made(n))
            .into_iter()
            .map(|name| {
                let data = fs::read(made(n).join(&name)).unwrap();
                (name, data)
            })
            .collect()
    };
    let untouched = vec![("0_0.arrow".to_string(), b"another run's".to_vec())];
    let beside = || -> Vec<String> {
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    };

    leave(0);
    let mut numbers = 0..;
    let session = Session::numbered(&target, || numbers.next().unwrap(), one_directory).unwrap();
    assert_eq!(session.written, made(1));
    let result = outputs(&given, "", &ran, &targets, "", &session).unwrap();
    published(session, &result).unwrap();
    opened(&files, |path| File::open(path)).unwrap();
    assert_eq!(listed(&target), ["0_0.arrow", "0_1.arrow", "session.binpb"]);
    assert_eq!(left(0), untouched);
    assert!(!made(1).exists());

    // Every name taken.
    fs::remove_dir_all(&target).unwrap();
    for n in 1..4 {
        leave(n);
    }
    let before = beside();
    let mut numbers = 0..;
    let found = Session::numbered(&target, || numbers.next().unwrap(), one_directory).err();
    let tried = (0..4)
        .map(|n| made(n).display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    assert_eq!(
        found,
        Some(Error::Io(format!(
            "{}: every name that the kernel tried for the directory that it writes the session \
             in was taken: {tried}",
            target.display()
        )))
    );
    assert!(!target.exists());
    assert_eq!(beside(), before);
    for n in 0..4 {
        assert_eq!(left(n), untouched);
    }

    // The first taken, and each of the others that it makes the session's
    // directory, as the test's check of identity says.
    for n in 1..4 {
        fs::remove_dir_all(made(n)).unwrap();
    }
    let mut numbers = 0..;
    let found = Session::numbered(&target, || numbers.next().unwrap(), |_, _| Ok(true)).err();
    assert_eq!(
        found,
        Some(Error::Io(format!(
            "{}: no name that the kernel tried for the directory that it writes the session in \
             was free: {} were taken, and the others were the session's directory on this \
             filesystem",
            target.display(),
            made(0).display()
        )))
    );
    assert_eq!(beside(), [format!(".{process}-0.writing")]);
    assert_eq!(left(0), untouched);
    fs::remove_dir_all(&directory).unwrap();
}

/// A raw plot of `name`, of one real vector `v(out)` of one point, `value`.
fn plot_of(name: &str, value: f64) -> Vec<u8> {
    let mut raw = format!(
        "Title: * a bench\nPlotname: {name}\nFlags: real\nNo. Variables: 1\n\
         No. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\nBinary:\n"
    )
    .into_bytes();
    raw.extend_from_slice(&value.to_le_bytes());
    raw
}

#[test]
fn a_session_is_published_whole_into_an_absent_or_empty_directory_alone() {
    // The stand-in writes the two plots that the case gives, and marks that
    // it ran.
    let (directory, ngspice) = stand_in(
        "kernel-publish",
        "#!/bin/sh\necho ran >> \"$WHERE/ran\"\n\
         cp \"$WHERE/first.raw\" 0_0.raw\ncp \"$WHERE/second.raw\" 0_1.raw\n",
    );
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let mut given = request("* deck\n");
    given.outputs = ["0_0.raw", "0_1.raw"]
        .into_iter()
        .map(|name| plot_output(name, "operating point", "op"))
        .collect();
    let session = directory.join("session");
    let files = files_in(&session, &["0_0.arrow", "0_1.arrow"]);
    let contents = || -> Vec<(String, Vec<u8>)> {
        listed(&session)
            .into_iter()
            .map(|name| {
                let data = fs::read(session.join(&name)).unwrap();
                (name, data)
            })
            .collect()
    };
    // Nothing of a run's own beside the session's directory: no directory
    // that it wrote.
    let beside = || -> Vec<String> {
        listed(&directory)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    };
    let runs = || fs::read_to_string(directory.join("ran")).map_or(0, |ran| ran.lines().count());
    fs::write(directory.join("first.raw"), plot_of("Operating Point", 1.5)).unwrap();
    fs::write(
        directory.join("second.raw"),
        plot_of("Operating Point", 2.5),
    )
    .unwrap();
    // Into an empty directory, as Bazel makes the parent of an action's
    // outputs: published whole.
    executed(&given, &directory, &solver, &files).unwrap();
    let complete = contents();
    let names: Vec<&str> = complete.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["0_0.arrow", "0_1.arrow", "session.binpb"]);
    assert_eq!(beside(), Vec::<String>::new());
    assert_eq!(runs(), 1);

    // Into a directory that holds a session already, or anything else, or a
    // file: refused as the caller's mistake before ngspice runs, the
    // session's directory left as it was and nothing beside it.
    let refused = |what: &str| {
        Error::Usage(format!(
            "{} {what}, where the kernel writes a session's directory, which is absent or \
             empty",
            session.display()
        ))
    };
    assert_eq!(
        executed(&given, &directory, &solver, &files).unwrap_err(),
        refused("holds files")
    );
    assert_eq!(contents(), complete);
    fs::remove_dir_all(&session).unwrap();
    fs::create_dir(&session).unwrap();
    fs::write(session.join("other"), b"kept").unwrap();
    assert_eq!(
        executed(&given, &directory, &solver, &files).unwrap_err(),
        refused("holds files")
    );
    assert_eq!(contents(), [("other".to_string(), b"kept".to_vec())]);
    fs::remove_dir_all(&session).unwrap();
    fs::write(&session, b"a file").unwrap();
    assert_eq!(
        executed(&given, &directory, &solver, &files).unwrap_err(),
        refused("isn't a directory")
    );
    assert_eq!(fs::read(&session).unwrap(), b"a file");
    assert_eq!(beside(), Vec::<String>::new());
    assert_eq!(runs(), 1);
    fs::remove_file(&session).unwrap();

    // A session that fails leaves an empty directory empty and a missing
    // one missing, with nothing beside it; one that passes into a missing
    // directory makes it. A title of a mebibyte is read past. Another run's
    // directory beside the session's, as a run that was stopped leaves, is
    // left as it was.
    fs::create_dir(&session).unwrap();
    let stopped = directory.join(".1-0.writing");
    fs::create_dir(&stopped).unwrap();
    fs::write(directory.join("second.raw"), plot_of("AC Analysis", 4.5)).unwrap();
    assert_eq!(
        executed(&given, &directory, &solver, &files).unwrap_err(),
        Error::Failed("0_1.raw: expected 'operating point', received 'AC Analysis'\n".to_string())
    );
    assert_eq!(contents(), Vec::new());
    fs::remove_dir(&session).unwrap();
    assert!(executed(&given, &directory, &solver, &files).is_err());
    assert!(!session.exists());
    let mut long = format!("Title: {}\n", "x".repeat(1 << 20)).into_bytes();
    long.extend_from_slice(&plot_of("Operating Point", 2.5));
    fs::write(directory.join("second.raw"), long).unwrap();
    fs::write(directory.join("first.raw"), plot_of("Operating Point", 1.5)).unwrap();
    executed(&given, &directory, &solver, &files).unwrap();
    assert_eq!(contents(), complete);
    assert_eq!(beside(), [".1-0.writing"]);
    assert!(stopped.is_dir());
    fs::remove_dir_all(&directory).unwrap();
}

/// The deadlines, in seconds, that a test of the deadline gives in turn,
/// until its stand-in has written its marker in the first half of one: a
/// loaded machine may not run the stand-in that far by a second. The last
/// leaves the test well within its timeout (BUILD.bazel).
const DEADLINES: [u64; 5] = [1, 2, 4, 8, 16];

/// Whether the stand-in wrote `marker`, a line, in the first half of its
/// `deadline` seconds, which began after `started`. What it wrote before
/// then the kernel has read by its deadline: it had the other half to read
/// it.
fn in_time(marker: &Path, started: SystemTime, deadline: u64) -> bool {
    let (Ok(text), Ok(written)) = (
        fs::read_to_string(marker),
        fs::metadata(marker).and_then(|metadata| metadata.modified()),
    ) else {
        return false;
    };
    // A file system's clock may be coarser than `started`'s: a time before
    // it is in time.
    let after = written.duration_since(started).unwrap_or_default();
    text.ends_with('\n') && after < Duration::from_secs(deadline) / 2
}

/// A release file, which `HOLDER` watches, and which is removed as this
/// is dropped, after the attempt that it is for or as a test panics.
struct Release(PathBuf);

impl Release {
    fn new(path: PathBuf) -> Release {
        fs::write(&path, "").unwrap();
        Release(path)
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Starts a process that holds ngspice's pipes, as a deck's `shell` command
/// may: a sleep of 60 s, which a subshell that doesn't hold them kills as
/// soon as $RELEASE is gone. Without a release, a kernel that waited for
/// the pipes would wait for the 60 s.
const HOLDER: &str = "(sleep 60 & exec >/dev/null 2>&1; i=0\n\
    while [ -e \"$RELEASE\" ] && [ \"$i\" -lt 600 ]; do sleep 0.1; i=$((i + 1)); done\n\
    kill $!) &\n";

/// Runs the stand-in `ngspice`, in `directory`, with each of `DEADLINES` in
/// turn, until it wrote `marker` in time, and returns that deadline and that
/// run's error; fails where it never did. Each run is past its deadline,
/// has a release file of its own ($RELEASE, `HOLDER`), removed as the run
/// returns, and is followed by `check`, whether or not it counts.
fn past_deadline(
    directory: &Path,
    ngspice: &Path,
    marker: &Path,
    check: impl Fn(),
) -> (u64, Error) {
    for deadline in DEADLINES {
        let _ = fs::remove_file(marker);
        let release = Release::new(directory.join(format!("release-{deadline}")));
        let solver = Solver {
            ngspice: ngspice.to_path_buf(),
            environment: vec![
                ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
                ("WHERE".into(), directory.into()),
                ("RELEASE".into(), release.0.clone().into()),
            ],
            deadline: Some(deadline),
        };
        let (started, began) = (SystemTime::now(), Instant::now());
        let files = files_in(&directory.join("session"), &["point.arrow"]);
        let error = executed(&request("* deck\n"), directory, &solver, &files).unwrap_err();
        let elapsed = began.elapsed();
        drop(release);
        let reached = in_time(marker, started, deadline);
        check();
        assert!(matches!(error, Error::Timeout(_)), "{error:?}");
        // Not the 60 s for which the stand-in, or a process that it
        // started, sleeps.
        assert!(elapsed < Duration::from_secs(30), "{elapsed:?}");
        if reached {
            return (deadline, error);
        }
    }
    panic!("the stand-in wrote {marker:?} in time by none of {DEADLINES:?} s");
}

/// That the process whose pid is in `written`, where it wrote all of it, is
/// gone: killed, and waited for by the kernel.
fn reaped(written: &Path) {
    let Some(pid) = fs::read_to_string(written)
        .ok()
        .filter(|pid| pid.ends_with('\n'))
    else {
        return;
    };
    let pid: libc::pid_t = pid.trim().parse().unwrap();
    assert!(pid > 0);
    // A live child gives 0 to WNOHANG; an unreaped zombie gives its pid.
    // Only ECHILD proves that the kernel has already waited for this child.
    let mut status = 0;
    // SAFETY: pid names one process, and status is a valid output pointer.
    assert_eq!(
        unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) },
        -1
    );
    assert_eq!(
        io::Error::last_os_error().raw_os_error(),
        Some(libc::ECHILD)
    );
    // ECHILD alone also describes a child that was reparented while alive.
    // Signal 0 sends no signal and must find no such process, including a
    // zombie. Unexpected errors (such as EPERM) fail rather than pass.
    // SAFETY: pid is positive, and signal 0 only probes its existence.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
}

#[test]
fn a_simulation_past_its_deadline_is_killed_and_fails() {
    // The stand-in execs its sleep, as //third_party/ngspice's launcher execs
    // ngspice, so the process that the kernel kills is the one that sleeps.
    // It writes its pid after its output, and the test retries with a longer
    // deadline until it had written it in time (`past_deadline`), as on a
    // loaded machine it may not have written anything by a deadline of a
    // second; every run whose pid it wrote, counted or not, killed and
    // reaped it.
    let (directory, ngspice) = stand_in(
        "kernel-deadline",
        "#!/bin/sh\necho started\necho \"$$\" > \"$WHERE/pid\"\nexec sleep 60\n",
    );
    let pid = directory.join("pid");
    let (deadline, error) = past_deadline(&directory, &ngspice, &pid, || reaped(&pid));
    assert_eq!(
        error,
        Error::Timeout(format!(
            "ngspice exceeded its {deadline} second timeout:\nstarted"
        ))
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_kernels_own_io_failures_are_not_the_sessions() {
    // An ngspice that isn't there, and an output that can't be read: the
    // kernel's I/O, which says nothing of the session, as a missing output
    // says of ngspice.
    let (directory, _) = stand_in("kernel-io", "#!/bin/sh\nexit 0\n");
    let solver = |ngspice: PathBuf| Solver {
        ngspice,
        environment: vec![("PATH".into(), std::env::var_os("PATH").unwrap_or_default())],
        deadline: Some(60),
    };
    let files = files_in(&directory.join("session"), &["point.arrow"]);
    let error = executed(
        &request("* deck\n"),
        &directory,
        &solver(directory.join("missing")),
        &files,
    )
    .unwrap_err();
    assert_eq!(
        error,
        Error::Io("can't run ngspice: No such file or directory (os error 2)".to_string())
    );
    let (_, unreadable) = stand_in(
        "kernel-io-output",
        "#!/bin/sh\n: > point.raw\nchmod 000 point.raw\n",
    );
    let error = executed(
        &request("* deck\n"),
        &directory,
        &solver(unreadable),
        &files,
    )
    .unwrap_err();
    assert!(
        matches!(&error, Error::Io(message) if message.starts_with("point.raw: ")),
        "{error:?}"
    );
    let (_, silent) = stand_in("kernel-io-missing", "#!/bin/sh\nexit 0\n");
    let error = executed(&request("* deck\n"), &directory, &solver(silent), &files).unwrap_err();
    assert_eq!(error, Error::Failed("missing point.raw:\n".to_string()));
    for name in ["kernel-io", "kernel-io-output", "kernel-io-missing"] {
        fs::remove_dir_all(scratch(name)).unwrap();
    }
}

/// Runs `script` as ngspice past its deadline (`past_deadline`), and returns
/// that deadline and its error. The script starts `HOLDER`, then writes its
/// pid, the marker; each run's release ends the holder as the run returns,
/// whether or not the pid was written by its deadline.
fn held_open(name: &str, script: &str) -> (u64, Error) {
    let (directory, ngspice) = stand_in(name, script);
    let found = past_deadline(&directory, &ngspice, &directory.join("held"), || {});
    fs::remove_dir_all(&directory).unwrap();
    found
}

#[test]
fn a_process_that_holds_ngspices_pipes_keeps_the_kernel_to_its_deadline() {
    // Killed at its deadline, while what it started holds its pipes.
    let (deadline, error) = held_open(
        "kernel-held-killed",
        &format!("#!/bin/sh\necho started\n{HOLDER}echo \"$!\" > \"$WHERE/held\"\nexec sleep 60\n"),
    );
    assert_eq!(
        error,
        Error::Timeout(format!(
            "ngspice exceeded its {deadline} second timeout:\nstarted"
        ))
    );
    // Exited with its plot written, but what it started holds its pipes past
    // the deadline, as Python's `subprocess.run` failed it.
    let (deadline, error) = held_open(
        "kernel-held-exited",
        &format!("#!/bin/sh\necho done\n{HOLDER}echo \"$!\" > \"$WHERE/held\"\nexit 0\n"),
    );
    assert_eq!(
        error,
        Error::Timeout(format!(
            "ngspice exceeded its {deadline} second timeout:\ndone"
        ))
    );
}
