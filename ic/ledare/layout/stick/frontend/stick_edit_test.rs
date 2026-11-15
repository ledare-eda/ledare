//! Runs `stick_edit` on an edit fixture: a move, which exits 0 and prints the
//! edited text, and in place, which writes it into the file; a refused
//! merge, which exits 1 and prints its diagnostic; and an edit that doesn't
//! parse, which exits 2.

use std::process::{Command, Output};

fn run(tool: &str, args: &[&str]) -> Output {
    Command::new(tool)
        .args(args)
        .output()
        .expect("stick_edit runs")
}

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
    let tool = file("--stick_edit");
    let fixture = file("--fixture");
    let text = std::fs::read_to_string(&fixture).expect("the fixture");
    let moved = text.replace(
        "                t_outn := track(wire(\"outn\", [contacts(pair, \"outn\"), outn_col])),\n                t_outp := track(wire(\"outp\", [contacts(pair, \"outp\"), outp_col])),\n",
        "                t_outp := track(wire(\"outp\", [contacts(pair, \"outp\"), outp_col])),\n                t_outn := track(wire(\"outn\", [contacts(pair, \"outn\"), outn_col])),\n",
    );
    assert_ne!(moved, text, "the fixture's tracks t_outn and t_outp");

    let out = run(&tool, &[&fixture, "move", "t_outp", "--above=t_outn"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), moved);

    let copy = std::path::Path::new(&std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"))
        .join("channel.stk");
    std::fs::write(&copy, &text).expect("a copy of the fixture");
    let copy = copy.to_string_lossy().into_owned();
    let out = run(
        &tool,
        &["--in-place", &copy, "move", "t_outp", "--above=t_outn"],
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(std::fs::read_to_string(&copy).expect("the copy"), moved);

    let out = run(
        &tool,
        &[&fixture, "merge", "t_outp", "t_outn", "--order=upper,lower"],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains(":32:17: `t_outp` stands below `t_outn`: a merge names the upper track first"),
        "{err}"
    );

    let out = run(&tool, &[&fixture, "merge", "t_outn", "t_outp"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("merge takes --order="), "{err}");
}
