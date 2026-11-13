//! Runs `stick_check` on two of the check fixtures, as a block's diagram in
//! its variants on gf180mcuD and sky130A: one that passes, which exits 0 and
//! prints the points that its symmetry statements leave without an image,
//! and one that fails, which exits 1 and prints each diagnostic once, with
//! the variants that it holds in; and with an argument that doesn't read,
//! which exits 2.

use std::process::{Command, Output};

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

fn run(runfiles: &runfiles::Runfiles, fixture: &str, variants: bool) -> Output {
    let file = |flag: &str| runfile(runfiles, flag);
    let mut command = Command::new(file("--stick_check"));
    command
        .arg(format!("--diagram={}", file(&format!("--{fixture}"))))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg("--message=ledare.stick_test.StickTestParameters")
        .arg("--pdks=gf180mcuD,sky130A")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")));
    if variants {
        for pdk in ["gf180mcuD", "sky130A"] {
            command.arg(format!(
                "--variant=fixture:{pdk}:{}:{}:{}:{}",
                file(&format!("--{fixture}_parameters")),
                file("--circuit"),
                file("--images"),
                file("--pdk")
            ));
        }
    } else {
        command.arg("--variant=fixture:gf180mcuD");
    }
    command.output().expect("stick_check runs")
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");

    let passes = run(&runfiles, "passes", true);
    let out = String::from_utf8_lossy(&passes.stdout);
    assert_eq!(passes.status.code(), Some(0), "{out}");
    assert!(
        out.contains("The points that no symmetry statement gives an image:"),
        "{out}"
    );
    assert!(
        out.contains("(in fixture on gf180mcuD, fixture on sky130A)"),
        "{out}"
    );
    assert!(out.ends_with("passes.stk: 2 of 2 variants pass\n"), "{out}");

    let fails = run(&runfiles, "order", true);
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    let diagnostic = "order.stk:23:70: `end()` is a wire's first join or its last \
                      (in fixture on gf180mcuD, fixture on sky130A)";
    assert_eq!(out.matches(diagnostic).count(), 1, "{out}");
    assert!(out.ends_with("order.stk: 0 of 2 variants pass\n"), "{out}");

    let wrong = run(&runfiles, "passes", false);
    let err = String::from_utf8_lossy(&wrong.stderr);
    assert_eq!(wrong.status.code(), Some(2), "{err}");
    assert!(err.contains("not --variant=name:pdk:"), "{err}");
}
