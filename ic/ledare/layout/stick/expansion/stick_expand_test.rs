//! Runs `stick_expand` on two of the fixtures, as a block's diagram in its
//! variant on gf180mcuD, each on its rows as the rows' crate places step
//! 1's declarations of it, which the test writes: one that it expands,
//! which exits 0 and writes the `Expanded` that the library makes, and with
//! `--text` that `Expanded` as text too, as `text::describe` writes it; and two
//! that it refuses, a wire on m1 that takes contacts and joins that state
//! `cuts`, which a later step draws, each of which exits 1, prints the
//! diagnostics at their places and writes nothing; and with an argument
//! that doesn't read, which exits 2. With `--leave-out`, which tests alone
//! pass, it expands the second of those with its `cuts` left out, printing
//! that it left them out and no kind that the variant doesn't hold, and
//! refuses a kind that it doesn't know, exiting 2.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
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

/// The fixture's variant, resolved, and its rows, placed.
fn variant_and_rows(
    runfiles: &runfiles::Runfiles,
    fixture: &str,
) -> (stick_frontend::Variant, Vec<u8>, Facts) {
    let pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes(runfiles, "--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes(runfiles, "--pdk")).unwrap();
    let circuit = bytes(runfiles, "--circuit");
    let facts = Facts::decode(&circuit, &bytes(runfiles, "--images"), layers).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, PARAMETERS, std::slice::from_ref(&pdk)).unwrap();
    let text = std::fs::read_to_string(runfile(runfiles, &format!("--{fixture}"))).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), PARAMETERS).unwrap();
    parameters
        .merge(&bytes(runfiles, &format!("--{fixture}_parameters")))
        .unwrap();
    let document = read(&text, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = stick_expansion::declarations(&variant, fixture, &text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&bytes(runfiles, "--pdk")).unwrap(),
    )
    .unwrap();
    (variant, rows.encode_to_vec(), facts)
}

fn run(runfiles: &runfiles::Runfiles, fixture: &str, rows: &str, output: &str) -> Output {
    run_with(runfiles, fixture, rows, output, &[])
}

/// `stick_expand` as [`run`] runs it, with `flags` after its own.
fn run_with(
    runfiles: &runfiles::Runfiles,
    fixture: &str,
    rows: &str,
    output: &str,
    flags: &[&str],
) -> Output {
    let file = |flag: &str| runfile(runfiles, flag);
    Command::new(file("--stick_expand"))
        .arg(format!("--diagram={}", file(&format!("--{fixture}"))))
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

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let tmp = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();

    let (variant, rows, facts) = variant_and_rows(&runfiles, "contacts");
    std::fs::write(path("contacts_rows.binpb"), &rows).unwrap();
    let text_path = path("contacts.txt");
    let expands = run_with(
        &runfiles,
        "contacts",
        &path("contacts_rows.binpb"),
        &path("contacts.binpb"),
        &[&format!("--text={text_path}")],
    );
    let err = String::from_utf8_lossy(&expands.stderr);
    assert_eq!(expands.status.code(), Some(0), "{err}");
    let written = Expanded::decode_from_slice(&std::fs::read(path("contacts.binpb")).unwrap())
        .expect("an Expanded");
    let rows = placed_rows(&rows);
    let expected = stick_expansion::expand(&variant, &rows, &facts).unwrap();
    assert_eq!(written, expected);
    assert!(!written.graph.as_option().unwrap().nodes.is_empty());
    // And as text, as the fixtures' golden holds it.
    let diagram = std::fs::read_to_string(runfile(&runfiles, "--contacts")).unwrap();
    assert_eq!(
        std::fs::read_to_string(&text_path).unwrap(),
        stick_expansion::text::describe(&expected, "contacts.stk", &diagram)
    );

    let (_, rows, _) = variant_and_rows(&runfiles, "on_m1");
    std::fs::write(path("on_m1_rows.binpb"), &rows).unwrap();
    let refused = run(
        &runfiles,
        "on_m1",
        &path("on_m1_rows.binpb"),
        &path("on_m1.binpb"),
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(1), "{out}");
    assert!(out.starts_with("on_m1.stk:10:46:"), "{out}");
    assert!(out.contains("(in fixture on gf180mcuD)"), "{out}");
    assert!(!tmp.join("on_m1.binpb").exists());

    let (cuts_variant, rows, cuts_facts) = variant_and_rows(&runfiles, "cuts");
    std::fs::write(path("cuts_rows.binpb"), &rows).unwrap();
    let refused = run(
        &runfiles,
        "cuts",
        &path("cuts_rows.binpb"),
        &path("cuts.binpb"),
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(1), "{out}");
    let cuts = "the expansion doesn't draw a join's `cuts` yet";
    assert!(out.contains(&format!("cuts.stk:9:44: {cuts}")), "{out}");
    assert!(out.contains(&format!("cuts.stk:11:46: {cuts}")), "{out}");
    assert!(!tmp.join("cuts.binpb").exists());

    // Its `cuts` left out, as a test alone asks, and the symmetry
    // statements, which it holds none of.
    let left = run_with(
        &runfiles,
        "cuts",
        &path("cuts_rows.binpb"),
        &path("cuts_left_out.binpb"),
        &["--leave-out=symmetry,cuts"],
    );
    let out = String::from_utf8_lossy(&left.stdout);
    let err = String::from_utf8_lossy(&left.stderr);
    assert_eq!(left.status.code(), Some(0), "{out}{err}");
    assert_eq!(out, "left out: cuts\n");
    let written = Expanded::decode_from_slice(&std::fs::read(path("cuts_left_out.binpb")).unwrap())
        .expect("an Expanded");
    let expected = stick_expansion::expand_leaving_out(
        &cuts_variant,
        &placed_rows(&rows),
        &cuts_facts,
        &[stick_expansion::NotYet::Cuts].into(),
    )
    .unwrap();
    assert_eq!(written, expected);

    let unknown = run_with(
        &runfiles,
        "cuts",
        &path("cuts_rows.binpb"),
        &path("x.binpb"),
        &["--leave-out=cuts,orders"],
    );
    let err = String::from_utf8_lossy(&unknown.stderr);
    assert_eq!(unknown.status.code(), Some(2), "{err}");
    assert!(
        err.contains("\"orders\" is no kind that it leaves out"),
        "{err}"
    );

    let wrong = run(
        &runfiles,
        "contacts",
        &path("absent.binpb"),
        &path("x.binpb"),
    );
    let err = String::from_utf8_lossy(&wrong.stderr);
    assert_eq!(wrong.status.code(), Some(2), "{err}");
    assert!(err.contains("absent.binpb"), "{err}");
}

/// The placed rows of their bytes.
fn placed_rows(bytes: &[u8]) -> placed_rust_proto::ledare::rows::Rows {
    placed_rust_proto::ledare::rows::Rows::decode_from_slice(bytes).unwrap()
}
