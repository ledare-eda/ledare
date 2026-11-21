//! Runs `stick_declarations` on a diagram with a subcell (stick_format.md,
//! "Subcells"), as a block's diagram in its variant on gf180mcuD: it exits
//! 1 at the subcell's `def`, as subcells aren't drawn yet, and writes
//! nothing, where `stick_check` reads and checks such a diagram whole.

use std::process::Command;

const PARAMETERS: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

/// A diagram of one subcell, which the block's layout calls.
const DIAGRAM: &str = "\
def stage():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(top),
                    vss := column(\"vss\"),
                    right_end(top),
                ],
                rows = [
                    top := rail(\"vss\", vss),
                ],
            ),
        ],
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cells(stage()),
            ],
        ),
    ],
)
";

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let file = |flag: &str| {
        let path = std::env::args()
            .find_map(|arg| arg.strip_prefix(&format!("{flag}=")).map(String::from))
            .unwrap_or_else(|| panic!("{flag} is required"));
        runfiles
            .rlocation(&path)
            .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
            .to_string_lossy()
            .into_owned()
    };
    let work = std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let diagram = work.join("subcell.stk");
    std::fs::write(&diagram, DIAGRAM).expect("the diagram");
    let output = work.join("declarations.binpb");
    let statements = work.join("statements.binpb");
    let out = Command::new(file("--stick_declarations"))
        .arg(format!("--diagram={}", diagram.display()))
        .arg(format!("--descriptors={}", file("--descriptors")))
        .arg(format!("--message={PARAMETERS}"))
        .arg("--pdks=gf180mcuD")
        .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
        .arg(format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            file("--parameters"),
            file("--circuit"),
            file("--images"),
            file("--pdk")
        ))
        .arg(format!("--output={}", output.display()))
        .arg(format!("--statements={}", statements.display()))
        .output()
        .expect("stick_declarations runs");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        printed.contains(
            "subcell.stk:1:5: the subcell `stage`: subcells aren't drawn yet, so a block's build \
             stops at a diagram that has one; `stick_check` reads and checks it"
        ),
        "{printed}"
    );
    assert!(
        !output.exists() && !statements.exists(),
        "it writes nothing"
    );
}
