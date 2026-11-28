// Tests of the block's golden test: its arguments as block_golden.py's
// parser took them, and its refusals; the files of arguments; the three
// files of each process, held to each other; the fingers that aren't the
// circuit's; and a whole run, on files of the test's own.

use super::*;
use cell_rust_proto::ledare::{Geometry, Library, Placement, Rect as RectMessage, Shape};
use circuit_rust_proto::ledare::{Module, module};

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_string()).collect()
}

fn usage(args: &[&str]) -> String {
    match parsed(strings(args)) {
        Err(Stop::Usage(words)) => words,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn the_arguments_are_read_as_argparse_read_them() {
    let options = parsed(strings(&[
        "--source=p/t.txtpb",
        "--target",
        "//p:t",
        "--drawing=gf180mcuD=_main/d",
        "--cel=gf180mcuD=_main/c",
        "--circuit",
        "gf180mcuD=_main/k",
        "--upd",
        "--written=/w",
    ]))
    .unwrap();
    assert_eq!(options.args.source, "p/t.txtpb");
    assert_eq!(options.args.target, "//p:t");
    assert!(options.args.update);
    assert_eq!(options.args.written, "/w");
    assert_eq!(options.drawing, ["gf180mcuD=_main/d"]);
    assert_eq!(options.cells, ["gf180mcuD=_main/c"]);
    assert_eq!(options.circuit, ["gf180mcuD=_main/k"]);
}

#[test]
fn what_argparse_refused_is_refused_in_its_words() {
    assert_eq!(
        usage(&["--target=t"]),
        "the following arguments are required: --source"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "x"]),
        "unrecognized arguments: x"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "--c=a"]),
        "ambiguous option: --c=a could match --changes, --child-layout, --cells, --circuit"
    );
    // A negative number, or a value with a space, is a value.
    let options = parsed(strings(&["--source", "-1", "--target", "-a b"])).unwrap();
    assert_eq!(
        (options.args.source, options.args.target),
        ("-1".into(), "-a b".into())
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "--update=1"]),
        "argument --update: ignored explicit argument '1'"
    );
    assert_eq!(
        usage(&["--source=s", "--target"]),
        "argument --target: expected one argument"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "--changes=x"]),
        "argument --changes: invalid choice: 'x' (choose from 'fingers+1', 'fingers*2', \
         'width*3/2', 'width*2/3', 'length*2', 'multiplier*2')"
    );
    assert_eq!(parsed(strings(&["-h"])), Err(Stop::Help));
}

#[test]
fn the_command_line_is_argparses_past_dashes_and_in_prefixes_and_flags() {
    // After the first `--`, each argument is a value, which no option took.
    assert_eq!(
        usage(&["--source=s", "--target=t", "--", "--help"]),
        "unrecognized arguments: -- --help"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "--", "-h"]),
        "unrecognized arguments: -- -h"
    );
    // No option takes the `--`, or a value past it, as its own.
    assert_eq!(
        usage(&["--target=t", "--source", "--", "s"]),
        "argument --source: expected one argument"
    );
    assert_eq!(
        usage(&["--target=t", "--source", "s", "--"]),
        "unrecognized arguments: --"
    );
    // A prefix names options before a space makes it a value.
    assert_eq!(
        usage(&["--source=s", "--target=t", "--c=two words"]),
        "ambiguous option: --c=two words could match --changes, --child-layout, --cells, \
         --circuit"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "--x y"]),
        "unrecognized arguments: --x y"
    );
    assert_eq!(
        usage(&["--source=s", "--target=t", "-g"]),
        "unrecognized arguments: -g"
    );
    // Help's one-dash flag with a tail, and its two strings in its errors.
    assert_eq!(parsed(strings(&["-hx"])), Err(Stop::Help));
    assert_eq!(
        usage(&["-h=x"]),
        "argument -h/--help: ignored explicit argument 'x'"
    );
    assert_eq!(
        usage(&["--help=x"]),
        "argument -h/--help: ignored explicit argument 'x'"
    );
    // An empty value is a value.
    let options = parsed(strings(&["--source=s", "--target=t", "--layout="])).unwrap();
    assert_eq!(options.layout.as_deref(), Some(""));
}

#[test]
fn an_rlocation_is_found_as_pythons_runfiles_find_it() {
    let at = directory("rlocations");
    std::fs::create_dir_all(at.join("_main/blocks")).unwrap();
    std::fs::write(at.join("_main/blocks/a"), "").unwrap();
    let files = eda::Runfiles::of(None, at.clone().into_os_string()).unwrap();
    assert_eq!(
        runfile_in(Some(&files), "_main/blocks/a"),
        Ok(at.join("_main/blocks/a"))
    );
    for rlocation in [
        "_main//blocks/a",
        "../a",
        "_main/../_main/blocks/a",
        "./_main/blocks/a",
        "_main/./blocks/a",
        "_main/blocks/.",
    ] {
        assert_eq!(
            runfile_in(Some(&files), rlocation),
            Err(raised(
                "ValueError",
                format!("path is not normalized: \"{rlocation}\"")
            )),
            "{rlocation}"
        );
    }
    assert_eq!(
        runfile_in(Some(&files), "\\a"),
        Err(raised(
            "ValueError",
            "path is absolute without a drive letter: \"\\a\""
        ))
    );
    assert_eq!(runfile_in(Some(&files), ""), Err(raised("ValueError", "")));
    assert_eq!(
        runfile_in(Some(&files), "_main/none"),
        Err(raised(
            "FileNotFoundError",
            "_main/none is not in the runfiles"
        ))
    );
}

#[test]
fn a_variable_set_empty_is_read_as_python_reads_it() {
    let name = "LEDARE_BLOCK_GOLDEN_TEST_EMPTY";
    // SAFETY: the tests run on one thread (BUILD.bazel's
    // `--test-threads=1`), so that none reads the environment meanwhile.
    unsafe { std::env::set_var(name, "") };
    assert_eq!(environment(name), Some(String::new()));
    unsafe { std::env::remove_var(name) };
    assert_eq!(environment(name), None);
    // A shard count set empty is Python's ValueError.
    let empty = |name: &str| (name == "TEST_TOTAL_SHARDS").then(String::new);
    let at = directory("empty");
    assert_eq!(
        test(
            &strings(&["--source=s", "--target=t", "--drawing=a=b"]),
            &empty,
            &runfiles(&at),
            &mut String::new()
        ),
        Err(raised(
            "ValueError",
            "invalid literal for int() with base 10: ''"
        ))
    );
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// The runfiles of a directory: each rlocation a file under it.
fn runfiles(at: &Path) -> impl Fn(&str) -> Result<PathBuf, Stop> + '_ {
    move |rlocation: &str| {
        let path = at.join(rlocation);
        if path.exists() {
            Ok(path)
        } else {
            Err(raised(
                "FileNotFoundError",
                format!("{rlocation} is not in the runfiles"),
            ))
        }
    }
}

#[test]
fn a_file_of_arguments_is_read_by_its_path_in_the_runfiles() {
    let at = directory("arguments");
    let inner = at.join("inner");
    std::fs::write(&inner, "--dump=/d\n").unwrap();
    std::fs::write(
        at.join("args"),
        format!("--source=s\r\n--target=t\n@{}\n", inner.display()),
    )
    .unwrap();
    let found = expanded(&strings(&["@args", "--update"]), &runfiles(&at)).unwrap();
    assert_eq!(found, ["--source=s", "--target=t", "--dump=/d", "--update"]);
    assert_eq!(
        expanded(&strings(&["@"]), &runfiles(&at)),
        Err(Stop::Usage(
            "@ names no file of arguments: give its path, @<rlocation>".into()
        ))
    );
    assert_eq!(
        expanded(&strings(&["@none"]), &runfiles(&at)),
        Err(raised("FileNotFoundError", "none is not in the runfiles"))
    );
}

fn rect(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> buffa::MessageField<RectMessage, buffa::Inline<RectMessage>> {
    buffa::MessageField::some(RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

/// A library on `pdk` of a top that places a child twice, each a square
/// of m1, and its circuit, of the top `top`.
fn layout(pdk: &str, top: &str) -> (Library, Package) {
    let square = |x0: i64| Shape {
        layer: "m1".into(),
        net: "a".into(),
        rect: rect(x0, 0, x0 + 100, 100),
        ..Default::default()
    };
    let child = Cell {
        name: "child".into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![square(0)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent = Cell {
        name: "top".into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![square(500), square(-300)],
            placements: vec![
                Placement {
                    name: "X2".into(),
                    cell: "child".into(),
                    x: 1_000,
                    ..Default::default()
                },
                Placement {
                    name: "X1".into(),
                    cell: "child".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![parent, child],
        top: "top".into(),
        pdk: pdk.into(),
        ..Default::default()
    };
    let module = |name: &str| Module {
        name: name.into(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let package = Package {
        modules: vec![module(top), module("child")],
        top: top.into(),
        ..Default::default()
    };
    (library, package)
}

/// The Drawing that a layout action writes of `library`: its cells sorted
/// and canonical, and the top's box.
fn drawing_of(library: &Library) -> Drawing {
    let mut cells = library.cells.clone();
    cells.sort_by(|a, b| a.name.cmp(&b.name));
    Drawing {
        cells: cells.into_iter().map(canonical).collect(),
        bbox: rect(-300, 0, 1_100, 100),
        description: "rows".into(),
        ..Default::default()
    }
}

/// The three files of `pdk` in `at`, of `library`, `package` and `drawing`.
fn written(at: &Path, pdk: &str, library: &Library, package: &Package, drawing: &Drawing) -> Drawn {
    let files = [
        ("drawing", drawing.encode_to_vec()),
        ("cells", library.encode_to_vec()),
        ("circuit", package.encode_to_vec()),
    ];
    for (name, bytes) in &files {
        std::fs::write(at.join(format!("{pdk}_{name}.binpb")), bytes).unwrap();
    }
    Drawn {
        pdk: pdk.into(),
        drawing: at.join(format!("{pdk}_drawing.binpb")),
        cells: at.join(format!("{pdk}_cells.binpb")),
        circuit: at.join(format!("{pdk}_circuit.binpb")),
    }
}

#[test]
fn a_layout_actions_files_are_read_and_held_to_each_other() {
    let at = directory("read");
    let (library, package) = layout("gf180mcuD", "top");
    let drawing = drawing_of(&library);
    let drawn = written(&at, "gf180mcuD", &library, &package, &drawing);
    let mut unrecognised = Vec::new();
    let entry = read_entry(&drawn, &mut unrecognised).unwrap();
    assert_eq!(entry.name, "gf180mcuD");
    assert_eq!(entry.drawing, Some(drawing.clone()));
    assert!(unrecognised.is_empty(), "{unrecognised:?}");
    // Fingers that aren't the circuit's: the entry, and their words.
    let mut lacking = package.clone();
    lacking.modules.truncate(1);
    let drawn = written(&at, "gf180mcuD", &library, &lacking, &drawing);
    assert_eq!(read_entry(&drawn, &mut unrecognised).unwrap(), entry);
    assert_eq!(
        unrecognised,
        [
            "gf180mcuD: top: its fingers aren't the schematic's MOSFETs':\n  X2 (child): the \
             circuit has no module child\n  X1 (child): the circuit has no module child"
        ]
    );
    // Of another process, another top, and a Drawing of other cells.
    let (other, circuit) = layout("sky130A", "bottom");
    let mut moved = drawing.clone();
    moved.bbox = rect(0, 0, 1, 1);
    let drawn = written(&at, "gf180mcuD", &other, &circuit, &moved);
    assert_eq!(
        read_entry(&drawn, &mut unrecognised),
        Err(python(
            "ValueError",
            format!(
                "gf180mcuD: the layout action's files disagree: the cells are of sky130A; the \
                 cells' top is top, the circuit's bottom; the Drawing's cells aren't the cells' \
                 ({}, {}, {})",
                drawn.drawing.display(),
                drawn.cells.display(),
                drawn.circuit.display()
            )
        ))
    );
    std::fs::write(&drawn.drawing, b"\xff").unwrap();
    assert_eq!(
        read_entry(&drawn, &mut unrecognised),
        Err(python(
            "DecodeError",
            "Error parsing message with type 'ledare.Drawing'"
        ))
    );
}

#[test]
fn a_drawing_is_read_as_protobuf_reads_it_but_in_what_no_writer_writes() {
    let at = directory("decoded");
    let (library, package) = layout("gf180mcuD", "top");
    let drawing = drawing_of(&library);
    let drawn = written(&at, "gf180mcuD", &library, &package, &drawing);
    let bytes = drawing.encode_to_vec();
    let read = |extra: &[u8]| {
        std::fs::write(&drawn.drawing, [&bytes[..], extra].concat()).unwrap();
        read_entry(&drawn, &mut Vec::new()).map(|entry| entry.drawing.unwrap())
    };
    // A million devices, past buffa's own bound on elements, which
    // protobuf hasn't.
    let many = read(&b"\x12\x00".repeat(1_000_000)).unwrap();
    assert_eq!(many.devices.len(), 1_000_000);
    // A tag of six bytes, which protobuf refuses: read, as every Rust
    // reader of the build's files reads it (decisions/pdks_and_tools.md).
    let long = read(b"\xa0\x86\x80\x80\x80\x00\x01").unwrap();
    assert_eq!(long.cells, drawing.cells);
    // A field of another wire type than its own, which protobuf keeps as
    // unknown, and a varint whose tenth byte holds bits past 64, which it
    // drops: refused by name.
    let path = drawn.drawing.display();
    assert_eq!(
        read(b"\x20\x01"),
        Err(python(
            "DecodeError",
            format!(
                "{path} holds a ledare.Drawing whose field 4 is of wire type 0, not 2: protobuf \
                 reads it as unknown, and Ledare's Rust readers refuse it, as no writer of \
                 protobuf writes it"
            )
        ))
    );
    assert_eq!(
        read(&[&b"\x98\x06"[..], &[0xff; 9], b"\x7f"].concat()),
        Err(python(
            "DecodeError",
            format!(
                "{path} holds a ledare.Drawing with a varint past ten bytes, or of ten whose \
                 last holds bits past 64: protobuf refuses the one and reads the other, and \
                 Ledare's Rust readers refuse both, as no writer of protobuf writes them"
            )
        ))
    );
}

#[test]
fn fingers_that_arent_the_circuits_fail_the_test_but_not_its_update() {
    let mut out = String::new();
    let problems =
        ["gf180mcuD: top: its fingers aren't the schematic's MOSFETs':\n  x".to_string()];
    assert_eq!(report(0, &problems, false, &mut out), 1);
    assert_eq!(
        out,
        "The fingers of 1 layouts aren't the schematic's:\ngf180mcuD: top: its fingers aren't the \
         schematic's MOSFETs':\n  x\n"
    );
    let mut out = String::new();
    assert_eq!(report(0, &problems, true, &mut out), 0);
    assert!(out.ends_with("The test fails until they are.\n"));
    assert_eq!(report(1, &[], false, &mut String::new()), 1);
}

#[test]
fn a_whole_test_reads_the_files_and_compares_them_with_the_golden_file() {
    let at = directory("whole");
    let (library, package) = layout("gf180mcuD", "top");
    let drawing = drawing_of(&library);
    written(&at, "gf180mcuD", &library, &package, &drawing);
    let entry = Entry {
        name: "gf180mcuD".into(),
        drawing: Some(drawing),
        error: String::new(),
    };
    std::fs::write(
        at.join("golden.txtpb"),
        golden::text(&[golden::golden(&entry)], "//p:t"),
    )
    .unwrap();
    std::fs::write(
        at.join("args"),
        "--source=p/golden.txtpb\n--target=//p:t\n--golden=golden.txtpb\n\
         --drawing=gf180mcuD=gf180mcuD_drawing.binpb\n--cells=gf180mcuD=gf180mcuD_cells.binpb\n\
         --circuit=gf180mcuD=gf180mcuD_circuit.binpb\n",
    )
    .unwrap();
    let none = |_: &str| None::<String>;
    let mut out = String::new();
    assert_eq!(
        test(&strings(&["@args"]), &none, &runfiles(&at), &mut out),
        Ok(0)
    );
    assert_eq!(out, "1 entry, as in p/golden.txtpb\n");
    // `--layout` given empty, which Python reads as not given.
    let mut out = String::new();
    assert_eq!(
        test(
            &strings(&["@args", "--layout="]),
            &none,
            &runfiles(&at),
            &mut out
        ),
        Ok(0)
    );
    assert_eq!(
        test(
            &strings(&["--source=s", "--target=t", "--layout="]),
            &none,
            &runfiles(&at),
            &mut String::new()
        ),
        Err(Stop::Usage(
            "give --layout, or --drawing, --cells and --circuit".into()
        ))
    );
    // A golden file that isn't UTF-8, in Python's words.
    std::fs::write(at.join("golden.txtpb"), b"# \xff").unwrap();
    assert_eq!(
        test(
            &strings(&["@args"]),
            &none,
            &runfiles(&at),
            &mut String::new()
        ),
        Err(raised(
            "UnicodeDecodeError",
            "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte"
        ))
    );
    std::fs::write(
        at.join("golden.txtpb"),
        golden::text(&[golden::golden(&entry)], "//p:t"),
    )
    .unwrap();
    // Given the drawing half's arguments.
    let mut out = String::new();
    assert_eq!(
        test(
            &strings(&["@args", "--changes=length*2"]),
            &none,
            &runfiles(&at),
            &mut out
        ),
        Err(Stop::Usage(
            "--layout, --parameters-file, --changes and --child-layout draw a layout, which \
             --drawing, --cells and --circuit read from a layout action"
                .into()
        ))
    );
    assert_eq!(
        test(
            &strings(&["--source=s", "--target=t"]),
            &none,
            &runfiles(&at),
            &mut out
        ),
        Err(Stop::Usage(
            "give --layout, or --drawing, --cells and --circuit".into()
        ))
    );
    assert_eq!(
        test(
            &strings(&[
                "--source=s",
                "--target=t",
                "--drawing=gf180mcuD=x",
                "--drawing=gf180mcuD=y"
            ]),
            &none,
            &runfiles(&at),
            &mut out
        ),
        Err(Stop::Usage("--drawing names gf180mcuD twice".into()))
    );
    assert_eq!(
        test(
            &strings(&[
                "--source=s",
                "--target=t",
                "--drawing=gf180mcuD=x",
                "--cells=sky130A=y"
            ]),
            &none,
            &runfiles(&at),
            &mut out
        ),
        Err(Stop::Usage(
            "--drawing, --cells and --circuit name a layout action's files on the same PDKs, not \
             on gf180mcuD, sky130A and none"
                .into()
        ))
    );
}

#[test]
fn the_drawing_halfs_entries_are_compared_with_the_golden_file() {
    // What block_golden.py's drawing half drew, a Drawing and an error, in
    // its order, handed over by `--entries`: held to the golden file, a
    // changed entry failing; the fingers that it found aren't the
    // schematic's failing the test; and the reading half's or the drawing
    // half's arguments refused beside it.
    use drawn_entries_rust_proto::ledare::DrawnEntry;
    let at = directory("entries");
    let (library, _) = layout("gf180mcuD", "top");
    let drawing = drawing_of(&library);
    let drawn = Entry {
        name: "gf180mcuD x fingers+1".into(),
        drawing: Some(drawing.clone()),
        error: String::new(),
    };
    let failed = Entry {
        name: "gf180mcuD x fingers*2".into(),
        drawing: None,
        error: "ValueError: can't split".into(),
    };
    let write = |entries: &[Entry], unrecognised: &[&str]| {
        let message = DrawnEntries {
            entries: entries
                .iter()
                .map(|e| DrawnEntry {
                    name: e.name.clone(),
                    result: Some(match &e.drawing {
                        Some(d) => drawn_entry::Result::Drawing(Box::new(d.clone())),
                        None => drawn_entry::Result::Error(e.error.clone()),
                    }),
                    ..Default::default()
                })
                .collect(),
            unrecognised: unrecognised.iter().map(|u| (*u).to_string()).collect(),
            ..Default::default()
        };
        std::fs::write(at.join("entries.binpb"), message.encode_to_vec()).unwrap();
    };
    std::fs::write(
        at.join("golden.txtpb"),
        golden::text(&[golden::golden(&drawn), golden::golden(&failed)], "//p:t"),
    )
    .unwrap();
    let entries = at.join("entries.binpb").display().to_string();
    let args = |more: &[&str]| {
        let mut args = strings(&[
            "--source=p/golden.txtpb",
            "--target=//p:t",
            "--golden=golden.txtpb",
        ]);
        args.push(format!("--entries={entries}"));
        args.extend(strings(more));
        args
    };
    let none = |_: &str| None::<String>;
    write(&[drawn.clone(), failed.clone()], &[]);
    let mut out = String::new();
    assert_eq!(test(&args(&[]), &none, &runfiles(&at), &mut out), Ok(0));
    assert_eq!(out, "2 entries, as in p/golden.txtpb\n");
    // An error's words changed: the entry differs, and the test fails.
    let mut changed = failed.clone();
    changed.error = "ValueError: can't split evenly".into();
    write(&[drawn.clone(), changed], &[]);
    let mut out = String::new();
    assert_eq!(test(&args(&[]), &none, &runfiles(&at), &mut out), Ok(1));
    assert!(
        out.starts_with(
            "p/golden.txtpb differs from what was drawn (1 of 2 entries new or changed):\n"
        ),
        "{out}"
    );
    assert!(out.contains("gf180mcuD x fingers*2"), "{out}");
    // Fingers that aren't the schematic's, as the drawing half found them.
    write(
        &[drawn.clone(), failed.clone()],
        &["gf180mcuD x fingers+1: x"],
    );
    let mut out = String::new();
    assert_eq!(test(&args(&[]), &none, &runfiles(&at), &mut out), Ok(1));
    assert!(
        out.ends_with(
            "The fingers of 1 layouts aren't the schematic's:\ngf180mcuD x fingers+1: x\n"
        ),
        "{out}"
    );
    for more in [["--changes=length*2"], ["--drawing=gf180mcuD=x"]] {
        assert_eq!(
            test(&args(&more), &none, &runfiles(&at), &mut String::new()),
            Err(Stop::Usage(
                "--entries hands over what block_golden.py drew, which neither --layout, \
                 --parameters-file, --changes and --child-layout nor --drawing, --cells and \
                 --circuit come with"
                    .into()
            ))
        );
    }
}
