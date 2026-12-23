// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `stick_expand` on three of the fixtures, as a block's diagram in
//! its variant on gf180mcuD, each on its rows as the rows' crate places
//! step 1's declarations of it, which the test writes: two that it
//! expands, which exit 0 and write the `Expanded` that the library makes,
//! the first with `--text` that `Expanded` as text too, as
//! `expanded_text::describe` writes it, and the second with its joins'
//! `cuts` among its statements; and one that it refuses, a wire on m1 that
//! takes contacts, which exits 1, prints the diagnostics at their places
//! and writes nothing; and with an argument that doesn't read, which exits
//! 2, as an argument that it no longer takes, `--leave-out`, does.
//!
//! And on a subcell's derived source, as the file's front end finds its part
//! and prints it apart (stick_format.md, "Subcells"), on the rows that its
//! declarations place: given its part (`--part`), it expands as the library
//! expands the derived source; given a part that isn't the one that its
//! derived source draws, it exits 1, at a line of the subcell's own, named
//! after it; and given both `--part` and `--subcells`, it exits 2.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, Scope, derived, evaluate, read,
    read_resolved, resolve, switches,
};

const PARAMETERS: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

/// The file that an rlocation path, an argument of the test's, names.
fn runfile(runfiles: &runfiles::Runfiles, flag: &str) -> String {
    let path = std::env::args()
        .find_map(|arg| arg.strip_prefix(&format!("{flag}=")).map(String::from))
        .unwrap_or_else(|| panic!("{flag} is required"));
    runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
        .to_string_lossy()
        .into_owned()
}

fn bytes(runfiles: &runfiles::Runfiles, flag: &str) -> Vec<u8> {
    std::fs::read(runfile(runfiles, flag)).expect(flag)
}

/// The diagram `text` (named `name`), resolved, and its rows, placed.
fn variant_and_rows(
    runfiles: &runfiles::Runfiles,
    name: &str,
    text: &str,
    fixture: &str,
) -> (stick_frontend::Variant, Vec<u8>, Facts) {
    let pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes(runfiles, "--pdk")).unwrap();
    let circuit = bytes(runfiles, "--circuit");
    let facts = Facts::decode(&circuit, &bytes(runfiles, "--images"), layers).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, PARAMETERS, std::slice::from_ref(&pdk)).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), PARAMETERS).unwrap();
    parameters
        .merge(&bytes(runfiles, &format!("--{fixture}_parameters")))
        .unwrap();
    let document = read(text, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = stick_expansion::declarations(&variant, name, text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&bytes(runfiles, "--pdk")).unwrap(),
        &Library::decode_from_slice(&bytes(runfiles, "--cells")).unwrap(),
    )
    .unwrap();
    (variant, rows.encode_to_vec(), facts)
}

fn run(
    runfiles: &runfiles::Runfiles,
    diagram: &str,
    fixture: &str,
    rows: &str,
    output: &str,
) -> Output {
    run_with(runfiles, diagram, fixture, rows, output, &[])
}

/// `stick_expand` as [`run`] runs it, with `flags` after its own.
fn run_with(
    runfiles: &runfiles::Runfiles,
    diagram: &str,
    fixture: &str,
    rows: &str,
    output: &str,
    flags: &[&str],
) -> Output {
    let file = |flag: &str| runfile(runfiles, flag);
    Command::new(file("--stick_expand"))
        .arg(format!("--diagram={diagram}"))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg(format!("--message={PARAMETERS}"))
        .arg("--pdks=gf180mcuD")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
        .arg(format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            file(&format!("--{fixture}_parameters")),
            file("--circuit"),
            file("--images"),
            file("--pdk")
        ))
        .arg(format!("--rows={rows}"))
        .arg(format!("--output={output}"))
        .args(flags)
        .output()
        .expect("stick_expand runs")
}

/// A diagram with all 8 ports of fixtures/circuit.txtpb pinned: `extra_rows`
/// sits inside the frame's `rows` between `pair` and `ground`.
fn pinned_diagram(extra_rows: &str) -> String {
    format!(
        "\
layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                outn_col := column(net(\"outn\"), to = [\"top\", \"bottom\"]),
                outp_col := column(net(\"outp\"), to = [\"top\", \"bottom\"]),
                mid_col := column(net(\"mid\"), to = [\"top\", \"bottom\"]),
                bias_col := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                vdd_col := column(net(\"vdd\"), to = [\"top\", \"bottom\"]),
                right_end(pair, ground),
            ],
            rows = [
                t_in := track(
                    w_inp := wire(net(\"inp\"), gate(pair), to = \"left\"),
                    w_inn := wire(net(\"inn\"), gate(pair), to = \"right\"),
                ),
                pair := row(\"M1 M2\", sd = \"down\"),
{extra_rows}\
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"outn\"), outn_col),
            expose(port(\"outp\"), outp_col),
            expose(port(\"mid\"), mid_col),
            expose(port(\"bias\"), bias_col),
            expose(port(\"vdd\"), vdd_col),
            expose(port(\"inp\"), edge_part(w_inp, \"left\")),
            expose(port(\"inn\"), edge_part(w_inn, \"right\")),
            expose(port(\"vss\"), ground),
        ],
    ),
)
"
    )
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let tmp = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();

    let contacts_text = pinned_diagram(
        "\
                t_outn := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col))),
                t_outp := track(wire(net(\"outp\"), in_order(contacts(pair), outp_col), layer = \"m3\")),
                t_tail := track(wire(net(\"tail\"), contacts(pair), contacts(tail))),
                tail := row(\"M0\", sd = \"up\"),
",
    );
    // Re-add tail to left_end/right_end for contacts_text.
    let contacts_text = contacts_text.replace("pair, ground", "pair, tail, ground");
    let contacts_path = path("contacts.stk");
    std::fs::write(&contacts_path, &contacts_text).unwrap();

    let (variant, rows, facts) =
        variant_and_rows(&runfiles, "contacts.stk", &contacts_text, "contacts");
    std::fs::write(path("contacts_rows.binpb"), &rows).unwrap();
    let text_path = path("contacts.txt");
    let expands = run_with(
        &runfiles,
        &contacts_path,
        "contacts",
        &path("contacts_rows.binpb"),
        &path("contacts.binpb"),
        &[&format!("--text={text_path}")],
    );
    let err = String::from_utf8_lossy(&expands.stderr);
    let out = String::from_utf8_lossy(&expands.stdout);
    assert_eq!(expands.status.code(), Some(0), "{out}{err}");
    let written = Expanded::decode_from_slice(&std::fs::read(path("contacts.binpb")).unwrap())
        .expect("an Expanded");
    let rows = placed_rows(&rows);
    let expected = stick_expansion::expand(&variant, &rows, &facts).unwrap();
    assert_eq!(written, expected);
    assert!(!written.graph.as_option().unwrap().nodes.is_empty());
    // And as text, as the fixtures' golden holds it.
    assert_eq!(
        std::fs::read_to_string(&text_path).unwrap(),
        expanded_text::describe(&expected, "contacts.stk", &contacts_text)
    );

    // An unpinned diagram is refused by `stick_expand` before expansion.
    let unpinned = run(
        &runfiles,
        &runfile(&runfiles, "--contacts"),
        "contacts",
        &path("contacts_rows.binpb"),
        &path("unpinned.binpb"),
    );
    let out = String::from_utf8_lossy(&unpinned.stdout);
    assert_eq!(unpinned.status.code(), Some(1), "{out}");
    assert!(
        out.contains(
            "the ports \"inp\", \"inn\", \"outp\", \"outn\", \"mid\", \"bias\", \"vdd\", \"vss\" \
             have no pin"
        ),
        "{out}"
    );
    assert!(!tmp.join("unpinned.binpb").exists());

    let on_m1_text = pinned_diagram(
        "                t_tail := track(wire(net(\"tail\"), contacts(pair), layer = \"m1\")),\n",
    );
    let on_m1_path = path("on_m1.stk");
    std::fs::write(&on_m1_path, &on_m1_text).unwrap();
    let (_, rows, _) = variant_and_rows(&runfiles, "on_m1.stk", &on_m1_text, "on_m1");
    std::fs::write(path("on_m1_rows.binpb"), &rows).unwrap();
    let refused = run(
        &runfiles,
        &on_m1_path,
        "on_m1",
        &path("on_m1_rows.binpb"),
        &path("on_m1.binpb"),
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(1), "{out}");
    assert!(out.starts_with("on_m1.stk:19:51:"), "{out}");
    assert!(out.contains("(in fixture on gf180mcuD)"), "{out}");
    assert!(!tmp.join("on_m1.binpb").exists());

    let cuts_text = pinned_diagram(
        "                t_tail := track(wire(net(\"tail\"), contacts(pair, cuts = \"one\"))),\n",
    )
    .replace(
        "w_inp := wire(net(\"inp\"), gate(pair), to = \"left\")",
        "w_inp := wire(net(\"inp\"), gate(pair, cuts = \"two_x\"), to = \"left\")",
    );
    let cuts_path = path("cuts.stk");
    std::fs::write(&cuts_path, &cuts_text).unwrap();
    let (cuts_variant, rows, cuts_facts) =
        variant_and_rows(&runfiles, "cuts.stk", &cuts_text, "cuts");
    std::fs::write(path("cuts_rows.binpb"), &rows).unwrap();
    let expands = run(
        &runfiles,
        &cuts_path,
        "cuts",
        &path("cuts_rows.binpb"),
        &path("cuts.binpb"),
    );
    let out = String::from_utf8_lossy(&expands.stdout);
    let err = String::from_utf8_lossy(&expands.stderr);
    assert_eq!(expands.status.code(), Some(0), "{out}{err}");
    assert_eq!(out, "");
    let written = Expanded::decode_from_slice(&std::fs::read(path("cuts.binpb")).unwrap())
        .expect("an Expanded");
    let expected =
        stick_expansion::expand(&cuts_variant, &placed_rows(&rows), &cuts_facts).unwrap();
    assert_eq!(written, expected);
    assert_eq!(written.statements.len(), 2, "{:?}", written.statements);

    let unknown = run_with(
        &runfiles,
        &cuts_path,
        "cuts",
        &path("cuts_rows.binpb"),
        &path("x.binpb"),
        &["--leave-out=cuts"],
    );
    let err = String::from_utf8_lossy(&unknown.stderr);
    assert_eq!(unknown.status.code(), Some(2), "{err}");
    assert!(err.contains("--leave-out: no flag that it takes"), "{err}");
    assert!(!tmp.join("x.binpb").exists());

    let wrong = run(
        &runfiles,
        &contacts_path,
        "contacts",
        &path("absent.binpb"),
        &path("x.binpb"),
    );
    let err = String::from_utf8_lossy(&wrong.stderr);
    assert_eq!(wrong.status.code(), Some(2), "{err}");
    assert!(err.contains("absent.binpb"), "{err}");

    subcell(&runfiles, &tmp);
}

/// A diagram of one subcell, `tail_source`, M0, which pins what crosses its
/// cut, and a block that draws M1, M2 and their loads, M3 and M4, and joins
/// the pair's tail to its pin: fixtures/ota_circuit.txtpb whole.
const SUBCELL: &str = "\
\"\"\"The note of the file, which no derived source holds.\"\"\"


def tail_source():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_t, bottom),
                    tail_col := column(net(\"tail\"), to = \"top\"),
                    bias_col := column(net(\"bias\"), to = \"bottom\"),
                    right_end(row_t, bottom),
                ],
                rows = [
                    t_tail := track(wire(net(\"tail\"), among(contacts(row_t), tail_col))),
                    row_t := row(\"M0\", sd = \"up\"),
                    t_bias := track(wire(net(\"bias\"), among(gate(row_t), bias_col))),
                    bottom := rail(net(\"vss\"), contacts(row_t)),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"tail\"), edge_part(tail_col, \"top\")),
                expose(net(\"bias\"), edge_part(bias_col, \"bottom\")),
                expose(net(\"vss\"), bottom),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(top, loads, sources, pair),
                right_end(top, loads, sources, pair),
            ],
            rows = [
                top := rail(net(\"vdd\"), contacts(loads)),
                loads := row(\"M3 | M4\", sd = \"down\"),
                t_out := track(
                    w_outn := wire(net(\"outn\"), contacts(loads)),
                    w_outp := wire(net(\"outp\"), contacts(loads)),
                ),
                sources := cell(tail_source()),
                t_tail := track(wire(net(\"tail\"), contacts(sources), contacts(pair))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    w_inp := wire(net(\"inp\"), gate(left(pair)), to = \"left\"),
                    w_inn := wire(net(\"inn\"), gate(right(pair)), to = \"right\"),
                ),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"vdd\"), top),
            expose(port(\"outn\"), w_outn),
            expose(port(\"outp\"), w_outp),
            expose(port(\"bias\"), contact_set(sources, net(\"bias\"))),
            expose(port(\"vss\"), contact_set(sources, net(\"vss\"))),
            expose(port(\"inp\"), edge_part(w_inp, \"left\")),
            expose(port(\"inn\"), edge_part(w_inn, \"right\")),
        ],
    ),
)
";

/// `stick_expand` on the diagram `diagram`, of fixtures/ota_circuit.txtpb in
/// the contacts fixture's parameters, with `flags` after its own.
fn run_on(runfiles: &runfiles::Runfiles, diagram: &str, flags: &[String]) -> Output {
    let file = |flag: &str| runfile(runfiles, flag);
    Command::new(file("--stick_expand"))
        .arg(format!("--diagram={diagram}"))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg(format!("--message={PARAMETERS}"))
        .arg("--pdks=gf180mcuD")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
        .arg(format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            file("--contacts_parameters"),
            file("--ota_circuit"),
            file("--images"),
            file("--pdk")
        ))
        .args(flags)
        .output()
        .expect("stick_expand runs")
}

/// `stick_expand` on `SUBCELL`'s subcell's derived source, as its chain
/// would run it.
fn subcell(runfiles: &runfiles::Runfiles, tmp: &std::path::Path) {
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();
    let pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes(runfiles, "--pdk")).unwrap();
    let circuit = bytes(runfiles, "--ota_circuit");
    let facts = Facts::decode(&circuit, &bytes(runfiles, "--images"), layers).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, PARAMETERS, std::slice::from_ref(&pdk)).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), PARAMETERS).unwrap();
    parameters
        .merge(&bytes(runfiles, "--contacts_parameters"))
        .unwrap();
    // The file's front end: its subcell's part, and its derived source.
    let document = read(SUBCELL, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switched = switches(&document, &parameters, pdk.clone());
    let whole = resolve(&document, &switched, &values, &facts).unwrap();
    let part = whole.subcells[0].part.clone();
    // The whole file's subcell carries its part for the centroid guard, as
    // its derived source of its scope does.
    assert_eq!(whole.subcells[0].variant.part.as_ref(), Some(&part));
    let text = derived(&document, Some("tail_source")).unwrap();
    let variant = read_resolved(
        &text,
        &schema,
        &parameters,
        pdk.clone(),
        &facts,
        Some(Scope::Subcell(&part, &[])),
    )
    .unwrap();
    assert_eq!(variant.part.as_ref(), Some(&part));
    let declarations = stick_expansion::declarations(&variant, "tail_source", &text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&bytes(runfiles, "--pdk")).unwrap(),
        &Library::decode_from_slice(&bytes(runfiles, "--cells")).unwrap(),
    )
    .unwrap();
    std::fs::write(path("source.stk"), &text).unwrap();
    std::fs::write(path("subcell_rows.binpb"), rows.encode_to_vec()).unwrap();
    std::fs::write(path("part.binpb"), part.message().encode_to_vec()).unwrap();
    let common = [
        format!("--rows={}", path("subcell_rows.binpb")),
        format!("--output={}", path("subcell.binpb")),
    ];
    let given = |extra: &[String]| -> Vec<String> { common.iter().chain(extra).cloned().collect() };
    let expands = run_on(
        runfiles,
        &path("source.stk"),
        &given(&[format!("--part={}", path("part.binpb"))]),
    );
    let out = String::from_utf8_lossy(&expands.stdout);
    let err = String::from_utf8_lossy(&expands.stderr);
    assert_eq!(expands.status.code(), Some(0), "{out}{err}");
    let written = Expanded::decode_from_slice(&std::fs::read(path("subcell.binpb")).unwrap())
        .expect("an Expanded");
    assert_eq!(
        written,
        stick_expansion::expand(&variant, &rows, &facts).unwrap()
    );
    // Another part: refused at a line of the derived source, after the
    // subcell's name.
    let mut other = part.clone();
    other.ports.retain(|net| net != "bias");
    std::fs::write(path("other_part.binpb"), other.message().encode_to_vec()).unwrap();
    std::fs::remove_file(path("subcell.binpb")).unwrap();
    let refused = run_on(
        runfiles,
        &path("source.stk"),
        &given(&[format!("--part={}", path("other_part.binpb"))]),
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    let bias_line = std::fs::read_to_string(path("source.stk"))
        .unwrap()
        .lines()
        .position(|line| line.contains("expose(net(\"bias\")"))
        .expect("bias in derived source")
        + 1;
    assert_eq!(refused.status.code(), Some(1), "{out}");
    assert!(
        out.starts_with(&format!("tail_source:{bias_line}:")) && out.contains("\"bias\""),
        "{out}"
    );
    assert!(!tmp.join("subcell.binpb").exists());
    // A derived source is a subcell's or the block's own layout's.
    let both = run_on(
        runfiles,
        &path("source.stk"),
        &given(&[
            format!("--part={}", path("part.binpb")),
            format!("--subcells={}", path("subcells")),
        ]),
    );
    let err = String::from_utf8_lossy(&both.stderr);
    assert_eq!(both.status.code(), Some(2), "{err}");
    assert!(err.contains("--part and --subcells"), "{err}");

    // Non-UTF-8 `--part` path opens directly by `OsStr` without panicking.
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    #[cfg(not(target_os = "macos"))]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let odd_part = tmp.join(OsStr::from_bytes(b"odd_\xff.part.binpb"));
        std::fs::write(&odd_part, part.message().encode_to_vec()).unwrap();
        let odd_out = tmp.join("odd_subcell.binpb");
        let mut odd_part_flag = OsString::from("--part=");
        odd_part_flag.push(odd_part.as_os_str());
        let file = |flag: &str| runfile(runfiles, flag);
        let odd_expands = Command::new(file("--stick_expand"))
            .arg(format!("--diagram={}", path("source.stk")))
            .arg(format!("--descriptors={}", file("--descriptors")))
            .arg(format!("--message={PARAMETERS}"))
            .arg("--pdks=gf180mcuD")
            .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
            .arg(format!(
                "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
                file("--contacts_parameters"),
                file("--ota_circuit"),
                file("--images"),
                file("--pdk")
            ))
            .arg(format!("--rows={}", path("subcell_rows.binpb")))
            .arg(format!("--output={}", odd_out.display()))
            .arg(&odd_part_flag)
            .output()
            .expect("stick_expand runs");
        assert_eq!(
            odd_expands.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&odd_expands.stderr)
        );
        let odd_written = Expanded::decode_from_slice(&std::fs::read(&odd_out).unwrap()).unwrap();
        assert_eq!(odd_written, written);
    }

    let file = |flag: &str| runfile(runfiles, flag);

    // Non-UTF-8 data arguments (`--message`, `--pdks`, `--free`, `--variant`
    // name/pdk) exit 2 with "not UTF-8" instead of panicking, both alone and
    // when followed by a later valid duplicate of the same flag.
    let valid_variant = format!(
        "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
        file("--contacts_parameters"),
        file("--ota_circuit"),
        file("--images"),
        file("--pdk")
    );
    for (flag, raw, follow_up) in [
        (
            "--message",
            b"--message=bad\xff".to_vec(),
            format!("--message={PARAMETERS}"),
        ),
        (
            "--pdks",
            b"--pdks=gf180mcuD\xff".to_vec(),
            "--pdks=gf180mcuD".to_string(),
        ),
        (
            "--free",
            b"--free=track\xff".to_vec(),
            "--free=*".to_string(),
        ),
        (
            "--variant",
            [
                b"--variant=bad\xff:gf180mcuD:".as_slice(),
                file("--contacts_parameters").as_bytes(),
                b":",
                file("--ota_circuit").as_bytes(),
                b":",
                file("--images").as_bytes(),
                b":",
                file("--pdk").as_bytes(),
            ]
            .concat(),
            valid_variant.clone(),
        ),
        (
            "--variant",
            [
                b"--variant=fixture:bad\xff:".as_slice(),
                file("--contacts_parameters").as_bytes(),
                b":",
                file("--ota_circuit").as_bytes(),
                b":",
                file("--images").as_bytes(),
                b":",
                file("--pdk").as_bytes(),
            ]
            .concat(),
            valid_variant.clone(),
        ),
    ] {
        for with_valid_after in [false, true] {
            let mut cmd = Command::new(file("--stick_expand"));
            cmd.arg(format!("--diagram={}", path("source.stk")))
                .arg(format!("--descriptors={}", file("--descriptors")))
                .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
                .arg(format!("--rows={}", path("subcell_rows.binpb")))
                .arg(format!("--output={}", path("unused.binpb")))
                .arg(format!("--part={}", path("part.binpb")));
            if flag != "--message" {
                cmd.arg(format!("--message={PARAMETERS}"));
            }
            if flag != "--pdks" {
                cmd.arg("--pdks=gf180mcuD");
            }
            if flag != "--variant" {
                cmd.arg(&valid_variant);
            }
            cmd.arg(OsString::from_vec(raw.clone()));
            if with_valid_after {
                cmd.arg(&follow_up);
            }
            let rejected = cmd.output().expect("stick_expand runs");
            let stderr = String::from_utf8_lossy(&rejected.stderr);
            assert_eq!(
                rejected.status.code(),
                Some(2),
                "{flag} (with_valid_after={with_valid_after}): {stderr}"
            );
            assert!(
                stderr.contains(&format!("{flag} is not UTF-8")),
                "{flag} (with_valid_after={with_valid_after}): {stderr}"
            );
        }
    }

    // Valid duplicate data flags keep last-wins semantics.
    let dup_out = tmp.join("dup_subcell.binpb");
    let dup_expands = Command::new(file("--stick_expand"))
        .arg(format!("--diagram={}", path("source.stk")))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg("--message=not.a.RealMessage")
        .arg(format!("--message={PARAMETERS}"))
        .arg("--pdks=sky130A")
        .arg("--pdks=gf180mcuD")
        .arg("--free=*")
        .arg("--free=")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
        .arg(format!(
            "--variant=other:sky130A:{}:{}:{}:{}",
            file("--contacts_parameters"),
            file("--ota_circuit"),
            file("--images"),
            file("--pdk")
        ))
        .arg(&valid_variant)
        .arg(format!("--rows={}", path("subcell_rows.binpb")))
        .arg(format!("--output={}", dup_out.display()))
        .arg(format!("--part={}", path("part.binpb")))
        .output()
        .expect("stick_expand runs");
    assert_eq!(
        dup_expands.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dup_expands.stderr)
    );
    let dup_written = Expanded::decode_from_slice(&std::fs::read(&dup_out).unwrap()).unwrap();
    assert_eq!(dup_written, written);

    // `--allow-unpinned-ports` is refused with `--part`: a subcell's cut ports
    // are always checked.
    let bad_flag = Command::new(file("--stick_expand"))
        .arg(format!("--diagram={}", path("source.stk")))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg(format!("--message={PARAMETERS}"))
        .arg("--pdks=gf180mcuD")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
        .arg(&valid_variant)
        .arg(format!("--rows={}", path("subcell_rows.binpb")))
        .arg(format!("--output={}", path("bad_flag.binpb")))
        .arg(format!("--part={}", path("part.binpb")))
        .arg("--allow-unpinned-ports")
        .output()
        .expect("stick_expand runs");
    let bad_err = String::from_utf8_lossy(&bad_flag.stderr);
    assert_eq!(bad_flag.status.code(), Some(2), "{bad_err}");
    assert!(
        bad_err.contains("--allow-unpinned-ports and --part"),
        "{bad_err}"
    );
}

/// The placed rows of their bytes.
fn placed_rows(bytes: &[u8]) -> placed_rust_proto::ledare::rows::Rows {
    placed_rust_proto::ledare::rows::Rows::decode_from_slice(bytes).unwrap()
}
