// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `stick_edit` on an edit fixture: a move, which exits 0 and prints the
//! edited text, and in place, which writes it into the file; a move in a
//! subcell named in its source spelling, `--subcell=ﬁx`, which reads as
//! `fix`; a move in a subcell that the diagram hasn't, and a refused merge, which
//! exit 1 and print their diagnostics; and an edit that doesn't
//! parse, which exits 2. And with the fixtures' schema and variants, as a
//! block's `<block>_stick_edit` gives them: a merge that the text alone
//! passes, refused where the variants stand its wires passing each other,
//! and a move that they pass; and a schema without its message, which exits
//! 2.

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

    // `--subcell` names the scope of the edit's tracks, which this diagram
    // hasn't.
    let out = run(
        &tool,
        &[
            "--subcell=load",
            &fixture,
            "move",
            "t_outp",
            "--above=t_outn",
        ],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("no subcell is named `load`: the diagram has none"),
        "{err}"
    );

    // A subcell's name in its source spelling, `ﬁx`, which reads as `fix`,
    // as Python normalizes a name: the edit finds it and moves its track.
    let subcell = std::fs::read_to_string(file("--subcell_fixture")).expect("the fixture");
    let spelled = subcell
        .replace("def load():", "def ﬁx():")
        .replace("cells(load())", "cells(ﬁx())");
    let written =
        std::path::Path::new(&std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR")).join("fix.stk");
    std::fs::write(&written, &spelled).expect("the spelled fixture");
    let written = written.to_string_lossy().into_owned();
    let out = run(
        &tool,
        &[
            "--subcell=ﬁx",
            &written,
            "move",
            "t_gate",
            "--below=t_drains",
        ],
    );
    let printed = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let (gate, drains) = (
        printed.find("t_gate := track").expect("t_gate"),
        printed.find("t_drains := track").expect("t_drains"),
    );
    assert!(drains < gate, "{printed}");
    assert!(printed.contains("def fix():"), "{printed}");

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
        err.contains(":35:17: `t_outp` stands below `t_outn`: a merge names the upper track first"),
        "{err}"
    );

    let out = run(&tool, &[&fixture, "merge", "t_outn", "t_outp"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("merge takes --order="), "{err}");

    // The block's schema and two variants of it, one on each PDK.
    let parameters = file("--parameters");
    let variant = |pdk: &str| {
        format!(
            "--variant={pdk}:{pdk}:{parameters}:{}:{}:{}",
            file("--circuit"),
            file("--images"),
            file("--pdk"),
        )
    };
    let schema = [
        format!("--descriptors={}", file("--descriptors")),
        "--message=ledare.stick_test.StickTestParameters".to_string(),
        "--pdks=gf180mcuD,sky130A".to_string(),
        format!("--pdk-descriptors={}", file("--pdk-descriptors")),
        variant("gf180mcuD"),
        variant("sky130A"),
    ];
    let with_schema = |words: &[&str]| -> Output {
        let mut args: Vec<&str> = schema.iter().map(String::as_str).collect();
        args.push(&fixture);
        args.extend_from_slice(words);
        run(&tool, &args)
    };
    let merge = [
        "merge",
        "t_cross_vss",
        "t_cross_tail",
        "--order=upper,lower",
    ];
    let mut words = vec![fixture.as_str()];
    words.extend_from_slice(&merge);
    let out = run(&tool, &words);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the text alone passes it: {out:?}"
    );
    let out = with_schema(&merge);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains(
            ":45:39: the wire on \"tail\" of `t_cross_tail` and the wire on \"vss\" of \
             `t_cross_vss` pass each other on m2, as the written order stands them: two \
             tracks merge only where their wires on a common layer can stand side by side \
             (in gf180mcuD on gf180mcuD, sky130A on sky130A)"
        ),
        "{err}"
    );
    let out = with_schema(&["move", "t_outp", "--above=t_outn"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), moved);

    let out = run(
        &tool,
        &[&schema[0], &fixture, "move", "t_outp", "--above=t_outn"],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("--message is required with the block's schema"),
        "{err}"
    );
}
