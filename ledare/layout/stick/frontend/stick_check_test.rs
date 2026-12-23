// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `stick_check` on three of the check fixtures, as a block's diagram
//! in its variants on gf180mcuD and sky130A: two that pass, which exit 0 and
//! print what their symmetry statements list, the points that none gives an
//! image and, of `listed_kinds.stk`, the free ends that none places; and
//! one that fails, which exits 1 and prints
//! each diagnostic once, with the variants that it holds in; and with an
//! argument that doesn't read, which exits 2.
//!
//! And on the derived sources of a check fixture with a subcell
//! (stick_format.md, "Subcells"), in one variant: the subcell's, given its
//! part (`--part`), and the block's own layout's, given a directory of its
//! subcells' parts (`--subcells`), each pass; the block's, given a directory
//! that isn't there, is refused at its call of a subcell of no part; and a
//! part given with two variants, of which it is of one, exits 2. And on the
//! derived sources of the fixtures of `same_metal` across subcells: the
//! block's own layout's, which states it of the pair that `pair` draws two
//! levels down, passes; `amp`'s, which states it of the pair that its callee
//! `pair` draws, is refused, as the whole file's front end refuses it. And
//! on the derived sources of the fixtures of statements by path: the
//! block's own layout's, which names the groups of XC, which it places, and
//! of XD, which its subcell `core` places, passes, as does `core`'s, which
//! waives XD's; another `core`, which waives the group of XC, which it
//! doesn't place, is refused, as the whole file's front end refuses it; a
//! block's own layout without subcells that names a block that it doesn't
//! place is refused; and a subcell two levels up from the block that it
//! waives, and the block's own layout over both, pass.

use std::process::{Command, Output};
use std::sync::Arc;

use buffa::Message;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, derived, evaluate, read,
    resolve, switches,
};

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
    let heading = "What the symmetry statements list: the points that none gives an image and the free ends that none places:";
    assert!(out.contains(heading), "{out}");
    assert!(
        out.contains("(in fixture on gf180mcuD, fixture on sky130A)"),
        "{out}"
    );
    assert!(out.ends_with("passes.stk: 2 of 2 variants pass\n"), "{out}");

    // Listed, not refused: two free ends that `mirror_x` pairs end to end,
    // which places neither (with every port of the block pinned so the
    // diagram passes `stick_check`).
    let tmp = std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let listed_path = tmp.join("listed_kinds.stk");
    std::fs::write(
        &listed_path,
        "\
layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                inp_col := column(net(\"inp\"), to = \"bottom\"),
                outn_col := column(net(\"outn\"), to = \"top\"),
                tail_col := column(net(\"tail\")),
                bias_col := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                vdd_col := column(net(\"vdd\"), to = [\"top\", \"bottom\"]),
                outp_col := column(net(\"outp\"), to = \"top\"),
                inn_col := column(net(\"inn\"), to = \"bottom\"),
                right_end(pair, ground),
            ],
            rows = [
                t_in := track(wire(net(\"inp\"), inp_col, free_end(\"right\")), wire(net(\"inn\"), inn_col, free_end(\"left\"))),
                t_out := track(
                    wire(net(\"outn\"), among(contacts(pair), outn_col)),
                    wire(net(\"outp\"), among(contacts(pair), outp_col)),
                ),
                t_tail := track(wire(net(\"tail\"), among(contacts(pair), tail_col))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_gates := track(
                    wire(net(\"inp\"), among(gate(pair), inp_col)),
                    wire(net(\"inn\"), among(gate(pair), inn_col)),
                ),
                ground := rail(net(\"vss\")),
            ],
            symmetry = [
                mirror_x(
                    nets = {net(\"inp\"): net(\"inn\"), net(\"outp\"): net(\"outn\")},
                    columns = {
                        inp_col: inn_col,
                        outn_col: outp_col,
                        tail_col: tail_col,
                    },
                ),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"inp\"), edge_part(inp_col, \"bottom\")),
            expose(port(\"outn\"), edge_part(outn_col, \"top\")),
            expose(port(\"bias\"), bias_col),
            expose(port(\"vdd\"), vdd_col),
            expose(port(\"outp\"), edge_part(outp_col, \"top\")),
            expose(port(\"inn\"), edge_part(inn_col, \"bottom\")),
            expose(port(\"vss\"), ground),
        ],
    ),
)
",
    )
    .unwrap();
    let listed = Command::new(runfile(&runfiles, "--stick_check"))
        .arg(format!("--diagram={}", listed_path.display()))
        .arg(format!(
            "--descriptors={}",
            runfile(&runfiles, "--descriptors")
        ))
        .arg("--message=ledare.stick_test.StickTestParameters")
        .arg("--pdks=gf180mcuD,sky130A")
        .arg(format!(
            "--pdk-descriptors={}",
            runfile(&runfiles, "--pdk-descriptors")
        ))
        .arg(format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            runfile(&runfiles, "--listed_kinds_parameters"),
            runfile(&runfiles, "--circuit"),
            runfile(&runfiles, "--images"),
            runfile(&runfiles, "--pdk")
        ))
        .arg(format!(
            "--variant=fixture:sky130A:{}:{}:{}:{}",
            runfile(&runfiles, "--listed_kinds_parameters"),
            runfile(&runfiles, "--circuit"),
            runfile(&runfiles, "--images"),
            runfile(&runfiles, "--pdk")
        ))
        .output()
        .expect("stick_check runs");
    let out = String::from_utf8_lossy(&listed.stdout);
    assert_eq!(listed.status.code(), Some(0), "{out}");
    assert!(out.contains(heading), "{out}");
    for said in [
        "listed_kinds.stk:16:57: the free end of a wire on \"inp\" on `t_in` is placed by no symmetry \
         statement: the statement at line 30 pairs it with free ends alone",
        "listed_kinds.stk:16:103: the free end of a wire on \"inn\" on `t_in` is placed by no symmetry \
         statement: the statement at line 30 pairs it with free ends alone",
    ] {
        assert_eq!(out.matches(said).count(), 1, "{said}\n{out}");
    }
    assert!(
        out.ends_with("listed_kinds.stk: 2 of 2 variants pass\n"),
        "{out}"
    );

    // An unpinned port of the block is refused by `stick_check` before lowering.
    let unpinned = run(&runfiles, "listed_kinds", true);
    let out = String::from_utf8_lossy(&unpinned.stdout);
    assert_eq!(unpinned.status.code(), Some(1), "{out}");
    assert!(
        out.contains(
            "listed_kinds.stk:4:1: the ports \"inp\", \"inn\", \"outp\", \"outn\", \"bias\", \
             \"vdd\", \"vss\" have no pin"
        ),
        "{out}"
    );
    assert!(
        out.ends_with("listed_kinds.stk: 0 of 2 variants pass\n"),
        "{out}"
    );

    let fails = run(&runfiles, "order", true);
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    let diagnostic = "order.stk:33:61: this column is in an `among` with contacts or gate \
                      straps of `tail`, but `columns` doesn't stand it within their ends \
                      (in fixture on gf180mcuD, fixture on sky130A)";
    assert_eq!(out.matches(diagnostic).count(), 1, "{out}");
    assert!(out.ends_with("order.stk: 0 of 2 variants pass\n"), "{out}");

    let wrong = run(&runfiles, "passes", false);
    let err = String::from_utf8_lossy(&wrong.stderr);
    assert_eq!(wrong.status.code(), Some(2), "{err}");
    assert!(err.contains("not --variant=name:pdk:"), "{err}");

    derived_sources(&runfiles);
    derived_same_metal(&runfiles);
    derived_paths(&runfiles);
}

/// `stick_check` on the derived sources of `subcells_pin_internal.stk`, of
/// its block, pair_circuit.txtpb, as `stick_declarations` writes them in its
/// variant on gf180mcuD.
fn derived_sources(runfiles: &runfiles::Runfiles) {
    let file = |flag: &str| runfile(runfiles, flag);
    let bytes = |flag: &str| std::fs::read(file(flag)).expect(flag);
    let tmp = std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();
    let message = "ledare.stick_test.StickTestParameters";
    let pool = Arc::new(DescriptorPool::decode(&bytes("--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes("--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes("--pdk")).unwrap();
    let facts = Facts::decode(&bytes("--internal_circuit"), &bytes("--images"), layers).unwrap();
    let pdks = [Pdk::new("gf180mcuD"), Pdk::new("sky130A")];
    let schema = Schema::new(&pool, message, &pdks).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), message).unwrap();
    parameters.merge(&bytes("--internal_parameters")).unwrap();
    let text = std::fs::read_to_string(file("--internal")).unwrap();
    let document = read(&text, &schema).unwrap();
    let pdk = pdks[0].clone();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let whole = resolve(
        &document,
        &switches(&document, &parameters, pdk),
        &values,
        &facts,
    )
    .unwrap();
    let part = &whole.subcells[0].part;
    std::fs::write(
        path("tail_source.stk"),
        derived(&document, Some("tail_source")).unwrap(),
    )
    .unwrap();
    std::fs::write(path("block.stk"), derived(&document, None).unwrap()).unwrap();
    let level = tmp.join("subcells/level_1/tail_source");
    std::fs::create_dir_all(&level).unwrap();
    std::fs::write(level.join("part.binpb"), part.message().encode_to_vec()).unwrap();
    let variant = |pdk: &str| {
        format!(
            "--variant=fixture:{pdk}:{}:{}:{}:{}",
            file("--internal_parameters"),
            file("--internal_circuit"),
            file("--images"),
            file("--pdk")
        )
    };
    let check = |diagram: &str, flags: &[String]| {
        Command::new(file("--stick_check"))
            .arg(format!("--diagram={}", path(diagram)))
            .arg(format!("--descriptors={}", file("--descriptors")))
            .arg(format!("--message={message}"))
            .arg("--pdks=gf180mcuD,sky130A")
            .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
            .args(flags)
            .output()
            .expect("stick_check runs")
    };
    let subcell = check(
        "tail_source.stk",
        &[
            variant("gf180mcuD"),
            format!("--part={}", level.join("part.binpb").display()),
        ],
    );
    let out = String::from_utf8_lossy(&subcell.stdout);
    assert_eq!(subcell.status.code(), Some(0), "{out}");
    assert!(
        out.ends_with("tail_source: 1 of 1 variants pass\n"),
        "{out}"
    );
    let block = check(
        "block.stk",
        &[
            variant("gf180mcuD"),
            format!("--subcells={}", path("subcells")),
        ],
    );
    let out = String::from_utf8_lossy(&block.stdout);
    assert_eq!(block.status.code(), Some(0), "{out}");
    let none = check(
        "block.stk",
        &[
            variant("gf180mcuD"),
            format!("--subcells={}", path("absent")),
        ],
    );
    let out = String::from_utf8_lossy(&none.stdout);
    assert_eq!(none.status.code(), Some(1), "{out}");
    assert!(
        out.contains("this row of cells calls the subcell `tail_source`, whose part isn't given"),
        "{out}"
    );
    let two = check(
        "tail_source.stk",
        &[
            variant("gf180mcuD"),
            variant("sky130A"),
            format!("--part={}", level.join("part.binpb").display()),
        ],
    );
    let err = String::from_utf8_lossy(&two.stderr);
    assert_eq!(two.status.code(), Some(2), "{err}");
    assert!(err.contains("give one --variant"), "{err}");
}

/// `stick_check` on the derived sources of `subcells_same_metal.stk` and
/// `subcells_same_metal_refused.stk`, of their block, pair_circuit.txtpb,
/// in their variant on gf180mcuD, with the parts that the passing one's
/// call tree gives, the same in both: the block's own layout, given its
/// subcells' directory, passes with its `same_metal` of M1 and M2, which
/// `pair` draws inside `amp`; `amp`, given its part and `pair`'s, is
/// refused for its own `same_metal` of them.
fn derived_same_metal(runfiles: &runfiles::Runfiles) {
    let file = |flag: &str| runfile(runfiles, flag);
    let bytes = |flag: &str| std::fs::read(file(flag)).expect(flag);
    let tmp = std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"))
        .join("same_metal");
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();
    let message = "ledare.stick_test.StickTestParameters";
    let pool = Arc::new(DescriptorPool::decode(&bytes("--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes("--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes("--pdk")).unwrap();
    let facts = Facts::decode(&bytes("--internal_circuit"), &bytes("--images"), layers).unwrap();
    let pdks = [Pdk::new("gf180mcuD"), Pdk::new("sky130A")];
    let schema = Schema::new(&pool, message, &pdks).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), message).unwrap();
    parameters.merge(&bytes("--same_metal_parameters")).unwrap();
    let pdk = pdks[0].clone();
    let passing = read(
        &std::fs::read_to_string(file("--same_metal")).unwrap(),
        &schema,
    )
    .unwrap();
    let refused = read(
        &std::fs::read_to_string(file("--same_metal_refused")).unwrap(),
        &schema,
    )
    .unwrap();
    let values = evaluate(&passing, &parameters, pdk.clone()).unwrap();
    let whole = resolve(
        &passing,
        &switches(&passing, &parameters, pdk),
        &values,
        &facts,
    )
    .unwrap();
    let part_of = |name: &str| {
        &whole
            .subcells
            .iter()
            .find(|s| s.name == name)
            .expect(name)
            .part
    };
    let amp_level = tmp.join("subcells/level_1/amp");
    let pair_level = tmp.join("subcells/level_2/pair");
    for (level, name) in [(&amp_level, "amp"), (&pair_level, "pair")] {
        std::fs::create_dir_all(level).unwrap();
        std::fs::write(
            level.join("part.binpb"),
            part_of(name).message().encode_to_vec(),
        )
        .unwrap();
    }
    std::fs::write(amp_level.join("call.pair"), b"").unwrap();
    std::fs::write(path("block.stk"), derived(&passing, None).unwrap()).unwrap();
    std::fs::write(path("amp.stk"), derived(&refused, Some("amp")).unwrap()).unwrap();
    let variant = format!(
        "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
        file("--same_metal_parameters"),
        file("--internal_circuit"),
        file("--images"),
        file("--pdk")
    );
    let check = |diagram: &str, flags: &[String]| {
        Command::new(file("--stick_check"))
            .arg(format!("--diagram={}", path(diagram)))
            .arg(format!("--descriptors={}", file("--descriptors")))
            .arg(format!("--message={message}"))
            .arg("--pdks=gf180mcuD,sky130A")
            .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
            .args(flags)
            .output()
            .expect("stick_check runs")
    };
    let block = check(
        "block.stk",
        &[variant.clone(), format!("--subcells={}", path("subcells"))],
    );
    let out = String::from_utf8_lossy(&block.stdout);
    assert_eq!(block.status.code(), Some(0), "{out}");
    let amp = check(
        "amp.stk",
        &[
            variant.clone(),
            format!("--part={}", amp_level.join("part.binpb").display()),
            format!("--callee={}", pair_level.join("part.binpb").display()),
        ],
    );
    let out = String::from_utf8_lossy(&amp.stdout);
    assert_eq!(amp.status.code(), Some(1), "{out}");
    for device in ["M1", "M2"] {
        let said = format!(
            "`same_metal` in the subcell `amp` names \"{device}\", which the subcell `pair` \
             draws"
        );
        assert_eq!(out.matches(&said).count(), 1, "{said}\n{out}");
    }
}

/// `stick_check` on the derived sources of `placed_paths.stk` and
/// `placed_paths_unplaced.stk`, of their block, placing_circuit.txtpb, in
/// their variant on gf180mcuD, with the part of `core` that the passing
/// one's call tree gives, the same in both: the block's own layout, given
/// its subcells' directory, passes with its statements of XC's and XD's
/// groups; the passing `core`, given its part, passes with its waiver of
/// XD's; the other is refused for its waiver of XC's.
fn derived_paths(runfiles: &runfiles::Runfiles) {
    let file = |flag: &str| runfile(runfiles, flag);
    let bytes = |flag: &str| std::fs::read(file(flag)).expect(flag);
    let tmp =
        std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR")).join("paths");
    let path = |name: &str| tmp.join(name).to_string_lossy().into_owned();
    let message = "ledare.stick_test.StickTestParameters";
    let pool = Arc::new(DescriptorPool::decode(&bytes("--descriptors")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&bytes("--pdk-descriptors")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &bytes("--pdk")).unwrap();
    let facts = Facts::decode(&bytes("--paths_circuit"), &bytes("--empty_images"), layers).unwrap();
    let pdks = [Pdk::new("gf180mcuD"), Pdk::new("sky130A")];
    let schema = Schema::new(&pool, message, &pdks).unwrap();
    let mut parameters = DynamicMessage::new_by_name(pool.clone(), message).unwrap();
    parameters.merge(&bytes("--paths_parameters")).unwrap();
    let pdk = pdks[0].clone();
    let read_file =
        |flag: &str| read(&std::fs::read_to_string(file(flag)).unwrap(), &schema).unwrap();
    let passing = read_file("--paths");
    let unplaced = read_file("--paths_unplaced");
    let values = evaluate(&passing, &parameters, pdk.clone()).unwrap();
    let whole = resolve(
        &passing,
        &switches(&passing, &parameters, pdk.clone()),
        &values,
        &facts,
    )
    .unwrap();
    let core = &whole.subcells[0].part;
    let level = tmp.join("subcells/level_1/core");
    std::fs::create_dir_all(&level).unwrap();
    std::fs::write(level.join("part.binpb"), core.message().encode_to_vec()).unwrap();
    std::fs::write(path("block.stk"), derived(&passing, None).unwrap()).unwrap();
    std::fs::write(path("core.stk"), derived(&passing, Some("core")).unwrap()).unwrap();
    std::fs::write(
        path("unplaced.stk"),
        derived(&unplaced, Some("core")).unwrap(),
    )
    .unwrap();
    let variant = format!(
        "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
        file("--paths_parameters"),
        file("--paths_circuit"),
        file("--empty_images"),
        file("--pdk")
    );
    let check = |diagram: &str, flags: &[String]| {
        Command::new(file("--stick_check"))
            .arg(format!("--diagram={}", path(diagram)))
            .arg(format!("--descriptors={}", file("--descriptors")))
            .arg(format!("--message={message}"))
            .arg("--pdks=gf180mcuD,sky130A")
            .arg(format!("--pdk-descriptors={}", file("--pdk-descriptors")))
            .args(flags)
            .output()
            .expect("stick_check runs")
    };
    let block = check(
        "block.stk",
        &[variant.clone(), format!("--subcells={}", path("subcells"))],
    );
    let out = String::from_utf8_lossy(&block.stdout);
    assert_eq!(block.status.code(), Some(0), "{out}");
    let part = format!("--part={}", level.join("part.binpb").display());
    let own = check("core.stk", &[variant.clone(), part.clone()]);
    let out = String::from_utf8_lossy(&own.stdout);
    assert_eq!(own.status.code(), Some(0), "{out}");
    let other = check("unplaced.stk", &[variant.clone(), part]);
    let out = String::from_utf8_lossy(&other.stdout);
    assert_eq!(other.status.code(), Some(1), "{out}");
    let said = "`allow_unrelated_conductors` in the subcell `core` names a group of \"XC\", which \
                it doesn't place";
    assert_eq!(out.matches(said).count(), 1, "{said}\n{out}");

    // A block's own layout without subcells that names a group of a block
    // that it doesn't place, given no subcells' directory.
    let root = read_file("--paths_root_unplaced");
    std::fs::write(path("root.stk"), derived(&root, None).unwrap()).unwrap();
    let refused = check(
        "root.stk",
        &[variant.clone(), format!("--subcells={}", path("none"))],
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(1), "{out}");
    for word in ["allow_unrelated_conductors", "same_metal"] {
        let said = format!(
            "`{word}` in the block's own layout names a group of \"XD\", which it doesn't place"
        );
        assert_eq!(out.matches(&said).count(), 1, "{said}\n{out}");
    }

    // Two levels down: `shell` waives the group of XD, which its callee
    // `core` places, and the block's own layout states its same metal.
    let nested = read_file("--paths_nested");
    let values = evaluate(&nested, &parameters, pdk.clone()).unwrap();
    let tree = resolve(
        &nested,
        &switches(&nested, &parameters, pdk.clone()),
        &values,
        &facts,
    )
    .unwrap();
    let part_of = |name: &str| {
        &tree
            .subcells
            .iter()
            .find(|s| s.name == name)
            .expect(name)
            .part
    };
    let shell = tmp.join("nested/level_1/shell");
    let core = tmp.join("nested/level_2/core");
    for (level, name) in [(&shell, "shell"), (&core, "core")] {
        std::fs::create_dir_all(level).unwrap();
        std::fs::write(
            level.join("part.binpb"),
            part_of(name).message().encode_to_vec(),
        )
        .unwrap();
    }
    std::fs::write(shell.join("call.core"), b"").unwrap();
    std::fs::write(path("nested.stk"), derived(&nested, None).unwrap()).unwrap();
    std::fs::write(path("shell.stk"), derived(&nested, Some("shell")).unwrap()).unwrap();
    let block = check(
        "nested.stk",
        &[variant.clone(), format!("--subcells={}", path("nested"))],
    );
    let out = String::from_utf8_lossy(&block.stdout);
    assert_eq!(block.status.code(), Some(0), "{out}");
    let waiving = check(
        "shell.stk",
        &[
            variant.clone(),
            format!("--part={}", shell.join("part.binpb").display()),
            format!("--callee={}", core.join("part.binpb").display()),
        ],
    );
    let out = String::from_utf8_lossy(&waiving.stdout);
    assert_eq!(waiving.status.code(), Some(0), "{out}");
}
