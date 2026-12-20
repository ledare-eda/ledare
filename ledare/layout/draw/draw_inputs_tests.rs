// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `draw_inputs`: the readers of what a step is given,
// children's cells, callees and subcells, the
// circuit's blocks, each refusal in stick_layout.py's and diagram.py's
// words, which draw_test.py holds to the Python's own on whole command
// lines.

use super::*;
use buffa::Message;
use cell_rust_proto::ledare::Cell;
use circuit_rust_proto::ledare::Netlist;

/// A new directory of the test's own, `name`, in its temporary directory.
fn directory(name: &str) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let found = base.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("a directory");
    found
}

fn library(top: &str) -> Vec<u8> {
    Library {
        cells: vec![Cell {
            name: top.to_string(),
            ..Default::default()
        }],
        top: top.to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn part(name: &str) -> Vec<u8> {
    Part {
        name: name.to_string(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn os(given: impl AsRef<OsStr>) -> OsString {
    given.as_ref().to_os_string()
}

#[test]
fn a_childs_cells_of_no_target_or_no_path_are_refused_in_the_pythons_words() {
    let at = directory("children");
    let path = at.join("inv.binpb");
    std::fs::write(&path, library("inv")).expect("written");
    let given = os(format!("//b:inv|{}", path.display()));
    let children = children_of(&[given.clone(), given]).expect("read");
    let kept: Vec<(&str, &str)> = children
        .iter()
        .map(|child| (child.source(), child.top()))
        .collect();
    assert_eq!(kept, [("//b:inv's layout", "inv")]);
    for argument in ["no-bar", "|path", "target|"] {
        assert_eq!(
            children_of(&[os(argument)]).err(),
            Some(Failure::Refused(format!(
                "--child-cells={argument}: give a child's target and its cells, <target>|<path>"
            )))
        );
    }
    // A library that no row places is read, not made: an empty one, or one
    // whose top isn't there.
    std::fs::write(at.join("empty.binpb"), b"").expect("written");
    let empty = os(format!("//e:e|{}", at.join("empty.binpb").display()));
    assert_eq!(children_of(&[empty]).expect("read").len(), 1);
    let missing = children_of(&[os(format!("//m:m|{}", at.join("missing").display()))]).err();
    assert_eq!(
        missing.as_ref().map(Failure::said),
        Some(format!(
            "{0}: FileNotFoundError: [Errno 2] No such file or directory: '{0}'",
            at.join("missing").display()
        ))
    );
    // Each part apart, as a caller in a tool's process raises it again
    // (draw_failure.proto; commit d5eedcf6d).
    let Some(Failure::Raised(raised)) = missing else {
        panic!("a missing file is raised");
    };
    assert_eq!(raised.class, "FileNotFoundError");
    assert_eq!(raised.errno, Some(2));
    assert_eq!(
        raised.strerror.as_deref(),
        Some("No such file or directory")
    );
    assert_eq!(
        raised.filename.as_deref(),
        Some(at.join("missing").as_os_str().as_encoded_bytes())
    );
}

#[test]
fn callees_and_subcells_are_read_sorted_by_name_each_refusal_in_the_pythons_words() {
    let at = directory("callees");
    for name in ["zeta", "alpha"] {
        std::fs::write(at.join(format!("{name}.part")), part(name)).expect("written");
        std::fs::write(at.join(format!("{name}.cells")), library(name)).expect("written");
    }
    let callee = |name: &str| os(format!("{0}/{name}.part|{0}/{name}.cells", at.display()));
    let found = callees_of(&[callee("zeta"), callee("alpha")]).expect("read");
    let names: Vec<&str> = found.iter().map(name_of).collect();
    assert_eq!(names, ["alpha", "zeta"]);
    assert_eq!(
        callees_of(&[os("only")]).err(),
        Some(Failure::Refused(
            "--callee=only: give a callee's part and its cells, <part>|<cells>".to_string()
        ))
    );
    // A directory without `level_1` holds none; a part not named after its
    // directory is refused, keeping the given path prefix without `pathlib`
    // normalization.
    let parts = directory("parts");
    let cells = directory("parts_cells");
    let (given, cells_given) = (os(format!("{}//./", parts.display())), cells.as_os_str());
    assert!(subcells_of(&given, cells_given).expect("read").is_empty());
    std::fs::create_dir_all(parts.join("level_1/ring")).expect("made");
    std::fs::write(parts.join("level_1/ring/part.binpb"), part("rung")).expect("written");
    assert_eq!(
        subcells_of(&given, cells_given).err(),
        Some(Failure::Refused(format!(
            "{}//./level_1/ring: the part of 'rung', in ring's directory",
            parts.display()
        )))
    );
    std::fs::write(parts.join("level_1/ring/part.binpb"), part("ring")).expect("written");
    std::fs::create_dir_all(cells.join("ring")).expect("made");
    std::fs::write(cells.join("ring/cells.binpb"), library("ring")).expect("written");
    let found = subcells_of(&given, cells_given).expect("read");
    assert_eq!(found.iter().map(name_of).collect::<Vec<_>>(), ["ring"]);
}

#[test]
fn a_subcells_callees_must_be_those_that_its_part_names() {
    let at = directory("given");
    std::fs::write(at.join("a.part"), part("a")).expect("written");
    std::fs::write(at.join("a.cells"), library("a")).expect("written");
    let argv: Vec<OsString> = [
        "draw".to_string(),
        format!("--callee={0}/a.part|{0}/a.cells", at.display()),
        "--part=p".to_string(),
    ]
    .into_iter()
    .chain(
        [
            "--block=b",
            "--variant=v",
            "--pdk=p",
            "--descriptors=d",
            "--pdks=p",
            "--parameters-text=t",
            "--parameters=b",
            "--circuit-in=c",
            "--pdk-descriptor=d",
        ]
        .map(String::from),
    )
    .map(OsString::from)
    .collect();
    let arguments = draw_arguments::parse(&argv).expect("parsed");
    let named = Part {
        name: "outer".to_string(),
        subcells: vec!["a".to_string(), "b".to_string()],
        ..Default::default()
    };
    assert_eq!(
        subcells_given(&arguments, Some(&named)).err(),
        Some(Failure::Exit(
            "stick_layout draw: the subcell outer calls a, b, whose parts and cells are given a \
             --callee each, but those given are of a"
                .to_string()
        ))
    );
    let none = Part {
        name: "outer".to_string(),
        ..Default::default()
    };
    assert_eq!(
        subcells_given(&arguments, Some(&none)).err(),
        Some(Failure::Exit(
            "stick_layout draw: the subcell outer calls none, whose parts and cells are given a \
             --callee each, but those given are of a"
                .to_string()
        ))
    );
}

/// A circuit of top `top` and each module, `(name, the modules that its
/// instances place)`, a netlist each.
fn circuit(top: &str, modules: &[(&str, &[&str])]) -> Package {
    Package {
        top: top.to_string(),
        modules: modules
            .iter()
            .map(|(name, placed)| Module {
                name: name.to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: placed
                        .iter()
                        .enumerate()
                        .map(|(at, module)| Instance {
                            name: format!("X{at}"),
                            module: module.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_circuits_blocks_are_made_as_of_package_made_them() {
    let class = |package: &Package| blocks_of(package).err();
    assert_eq!(class(&circuit("t", &[("t", &["a"]), ("a", &[])])), None);
    assert_eq!(
        class(&circuit("t", &[("u", &[])])),
        Some(("StopIteration", String::new()))
    );
    // The first that a closure lacks, as its stack pops them: of `a`, its
    // last instance's first.
    assert_eq!(
        class(&circuit("t", &[("t", &["a"]), ("a", &["m1", "m2"])])),
        Some(("KeyError", "no module named 'm2'".to_string()))
    );
    // Of the top's instances in their order: `b`'s closure lacks none, and
    // `c`'s lacks `m`.
    assert_eq!(
        class(&circuit(
            "t",
            &[("t", &["b", "c"]), ("b", &[]), ("c", &["m"])]
        )),
        Some(("KeyError", "no module named 'm'".to_string()))
    );
    // A block that places itself, at any depth, or the top.
    assert_eq!(
        class(&circuit(
            "t",
            &[("t", &["a"]), ("a", &["b"]), ("b", &["a"])]
        ))
        .map(|(class, _)| class),
        Some("RecursionError")
    );
    assert_eq!(
        class(&circuit("t", &[("t", &["t"])])).map(|(class, _)| class),
        Some("RecursionError")
    );
    // Blocks that nest past LEVELS, and as deep as it.
    let chain = |depth: usize| -> Package {
        let names: Vec<String> = (0..=depth).map(|at| format!("m{at}")).collect();
        let placed: Vec<Vec<&str>> = (0..=depth)
            .map(|at| {
                names
                    .get(at + 1)
                    .map(|name| vec![name.as_str()])
                    .unwrap_or_default()
            })
            .collect();
        let modules: Vec<(&str, &[&str])> = names
            .iter()
            .zip(&placed)
            .map(|(name, placed)| (name.as_str(), placed.as_slice()))
            .collect();
        circuit("m0", &modules)
    };
    assert_eq!(class(&chain(LEVELS)), None);
    assert_eq!(
        class(&chain(LEVELS + 1)).map(|(class, _)| class),
        Some("RecursionError")
    );
    // The last of a name, but the top's first.
    let mut two = circuit("t", &[("t", &["a"]), ("a", &["m"]), ("a", &[])]);
    assert_eq!(class(&two), None);
    two.modules.swap(1, 2);
    assert_eq!(
        class(&two),
        Some(("KeyError", "no module named 'm'".to_string()))
    );
}

#[test]
fn a_wide_circuits_blocks_are_made_reading_each_module_once() {
    // A top of 2,000 instances, each of its own module, which places one
    // hub of 2,000 leaves: each closure after the first finds the hub
    // whole, where of_package's closures read the hub's leaves from each,
    // 4,000,000 times.
    const N: usize = 2_000;
    let names: Vec<String> = (0..N).map(|at| format!("m{at}")).collect();
    let leaves: Vec<String> = (0..N).map(|at| format!("leaf{at}")).collect();
    let top: Vec<&str> = names.iter().map(String::as_str).collect();
    let hub: Vec<&str> = leaves.iter().map(String::as_str).collect();
    let mut modules: Vec<(&str, &[&str])> = vec![("t", &top), ("hub", &hub)];
    for name in &names {
        modules.push((name.as_str(), &["hub"]));
    }
    for leaf in &leaves {
        modules.push((leaf.as_str(), &[]));
    }
    let package = circuit("t", &modules);
    CLOSED.with(|closed| closed.set(0));
    assert_eq!(blocks_of(&package), Ok(()));
    assert_eq!(CLOSED.with(|closed| closed.get()), 2 * N + 1);
}

#[test]
fn non_utf8_child_target_and_data_flags_are_refused() {
    use std::os::unix::ffi::OsStringExt;
    let at = directory("non_utf8_data");
    let path = at.join("inv.binpb");
    std::fs::write(&path, library("inv")).expect("written");
    let mut bad_child = b"//bad\xff|".to_vec();
    bad_child.extend_from_slice(path.as_os_str().as_bytes());
    assert_eq!(
        children_of(&[OsString::from_vec(bad_child)]).err(),
        Some(Failure::Unread(
            "--child-cells target is not UTF-8".to_string()
        ))
    );
    #[cfg(not(target_os = "macos"))]
    {
        // A valid target with a non-UTF-8 file path opens directly by `OsStr`.
        let odd_path = at.join(OsStr::from_bytes(b"odd_\xff.binpb"));
        std::fs::write(&odd_path, library("inv")).expect("written");
        let mut odd_child = b"//b:inv|".to_vec();
        odd_child.extend_from_slice(odd_path.as_os_str().as_bytes());
        let children = children_of(&[OsString::from_vec(odd_child)]).expect("read");
        assert_eq!(children.len(), 1);
    }
}

/// A file named `name` that imports `imports`.
fn file(name: &str, imports: &[&str]) -> FileDescriptorProto {
    FileDescriptorProto {
        name: Some(name.to_string()),
        dependency: imports.iter().map(|import| import.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn a_descriptor_sets_files_are_added_as_get_messages_added_them() {
    let class = |files: &[FileDescriptorProto]| added_in_order(files).err().map(|(class, _)| class);
    // Each file's imports first, in any order given.
    assert_eq!(
        class(&[file("a", &["b"]), file("b", &["c"]), file("c", &[])]),
        None
    );
    assert_eq!(
        class(&[file("c", &[]), file("b", &["c"]), file("a", &["b"])]),
        None
    );
    // A cycle, of files that import each other or itself, or a file that
    // isn't there: a TypeError.
    assert_eq!(
        class(&[file("a", &["b"]), file("b", &["a"])]),
        Some("TypeError")
    );
    assert_eq!(class(&[file("a", &["a"])]), Some("TypeError"));
    assert_eq!(
        added_in_order(&[file("a", &["nowhere"])]),
        Err((
            "TypeError",
            "Couldn't build proto file into descriptor pool: Depends on file 'nowhere', but it \
             has not been loaded"
                .to_string()
        ))
    );
    // A chain of imports as long as IMPORTS, and past it.
    let chain = |length: usize| -> Vec<FileDescriptorProto> {
        let names: Vec<String> = (0..length).map(|at| format!("f{at}")).collect();
        (0..length)
            .map(|at| match names.get(at + 1) {
                Some(next) => file(&names[at], &[next.as_str()]),
                None => file(&names[at], &[]),
            })
            .rev()
            .collect()
    };
    assert_eq!(class(&chain(IMPORTS)), None);
    assert_eq!(class(&chain(IMPORTS + 1)), Some("RecursionError"));
    // 10,000 files, each importing the fifty before it: each import found by
    // its name, where scanning the names for each of the 500,000 imports
    // compared about 2,500,000,000. Timed, as it counts no comparisons: the
    // scan takes many seconds where this takes milliseconds.
    let names: Vec<String> = (0..10_000).map(|at| format!("f{at}")).collect();
    let many: Vec<FileDescriptorProto> = (0..10_000usize)
        .map(|at| {
            let imports: Vec<&str> = names[at.saturating_sub(50)..at]
                .iter()
                .map(String::as_str)
                .collect();
            file(&names[at], &imports)
        })
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(class(&many), None);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn child_binding_supports_legacy_two_part_and_checked_four_part_entries() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Rect as RectMsg, cell};
    use cell_tree::Tree;
    use physical_interface_rust_proto::ledare::{InterfaceIdentity, PhysicalInterface};

    let at = directory("child_binding_modes");
    let lib_bytes = Library {
        cells: vec![Cell {
            name: "inv".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
        top: "inv".to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    let lib_path = at.join("inv.binpb");
    std::fs::write(&lib_path, &lib_bytes).expect("written");

    let child_arg = OsString::from(format!("//pkg:inv|{}", lib_path.display()));

    // Legacy binding (`legacy|field|target_label`) attaches field & target without interface,
    // including diagnostic target labels containing `|`.
    let legacy_binding = OsString::from("legacy|drawn|//pkg:inv|with|pipes");
    let mut legacy = children_of_with_bindings(std::slice::from_ref(&child_arg), &[legacy_binding])
        .expect("legacy binding");
    assert!(legacy.has_field_bindings());
    assert_eq!(
        legacy.of_field("X1", "drawn", "inv", "sky130A"),
        Ok(0),
        "field lookup must succeed"
    );
    assert!(legacy.of_field("X1", "other", "inv", "sky130A").is_err());

    // 4-part checked binding (`field|target_label|interface|expected_identity`).
    let tree = Tree::read(lib_bytes).expect("tree");
    let fp = physical_interface::top_cell_fingerprint(&tree).expect("fingerprint");
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "//pkg:inv".to_string(),
            top_cell: "inv".to_string(),
            pdk: "sky130A".to_string(),
            pdk_rules_digest: "pdk-rules".to_string(),
            cell_fingerprint: fp,
            declarations_digest: "decl".to_string(),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(RectMsg {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 10,
            ..Default::default()
        }),
        ports: vec![physical_interface_rust_proto::ledare::InterfacePort {
            name: "a".to_string(),
            can_leave_open: false,
            single_unnamed_site: true,
            sites: vec![physical_interface_rust_proto::ledare::Site {
                key: String::new(),
                layer: "m1".to_string(),
                region: MessageField::some(
                    physical_interface_rust_proto::ledare::CanonicalRegion {
                        slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                            x0: 0,
                            x1: 10,
                            y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                                y0: 0,
                                y1: 10,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = physical_interface::expected_identity_of(&iface).expect("expected identity");
    let iface_path = at.join("inv_iface.binpb");
    let expected_path = at.join("inv_expected.binpb");
    std::fs::write(&iface_path, iface.encode_to_vec()).expect("iface");
    std::fs::write(&expected_path, expected.encode_to_vec()).expect("expected");

    let checked_binding = OsString::from(format!(
        "checked|drawn|{}|{}|//pkg:inv",
        iface_path.display(),
        expected_path.display()
    ));
    let mut checked =
        children_of_with_bindings(std::slice::from_ref(&child_arg), &[checked_binding])
            .expect("checked binding");
    assert_eq!(checked.of_field("X1", "drawn", "inv", "sky130A"), Ok(0));
    assert_eq!(checked.of_module("X1", "inv", "sky130A"), Ok(0));

    // Empty-field checked binding (`checked||interface|expected_identity|target_label`) parses
    // cleanly, keeps `has_field_bindings() == false`, and validates checked pair +
    // pdk_rules_digest via unqualified `of_module`.
    let empty_field_binding = OsString::from(format!(
        "checked||{}|{}|//pkg:inv",
        iface_path.display(),
        expected_path.display()
    ));
    let mut unqual_checked =
        children_of_with_bindings(std::slice::from_ref(&child_arg), &[empty_field_binding])
            .expect("empty-field 4-part binding");
    assert!(!unqual_checked.has_field_bindings());
    unqual_checked.set_pdk_rules_digest("pdk-rules".to_string());
    assert_eq!(unqual_checked.of_module("X1", "inv", "sky130A"), Ok(0));
    unqual_checked.set_pdk_rules_digest("different-pdk-rules".to_string());
    let err = unqual_checked
        .of_module("X1", "inv", "sky130A")
        .expect_err("empty-field 4-part binding must reject stale pdk_rules_digest");
    assert!(err.contains("pdk_rules_digest"), "{err}");

    // Configuring an active PDK descriptor digest enforces pdk_rules_digest matching
    // on both of_field and unqualified of_module.
    checked.set_pdk_rules_digest("pdk-rules".to_string());
    assert_eq!(checked.of_field("X1", "drawn", "inv", "sky130A"), Ok(0));
    checked.set_pdk_rules_digest("different-pdk-rules".to_string());
    let err = checked
        .of_field("X1", "drawn", "inv", "sky130A")
        .expect_err("stale pdk_rules_digest must be refused by of_field");
    assert!(err.contains("pdk_rules_digest"), "{err}");
    let err = checked
        .of_module("X1", "inv", "sky130A")
        .expect_err("stale pdk_rules_digest must be refused by unqualified of_module");
    assert!(err.contains("pdk_rules_digest"), "{err}");

    // Mutating `can_leave_open` while retaining the original expectation is rejected
    // by BOTH of_field and unqualified of_module (including empty-field 4-part bindings).
    let mut mutated_iface = iface;
    mutated_iface.ports[0].can_leave_open = true;
    let mutated_iface_path = at.join("inv_mutated_iface.binpb");
    std::fs::write(&mutated_iface_path, mutated_iface.encode_to_vec()).expect("mutated");
    let mutated_binding = OsString::from(format!(
        "checked|drawn|{}|{}|//pkg:inv",
        mutated_iface_path.display(),
        expected_path.display()
    ));
    let mut mutated =
        children_of_with_bindings(std::slice::from_ref(&child_arg), &[mutated_binding])
            .expect("binding decoded");
    let err = mutated
        .of_field("X1", "drawn", "inv", "sky130A")
        .expect_err("of_field must reject mutated checked interface");
    assert!(err.contains("interface_digest"), "{err}");
    let err = mutated
        .of_module("X1", "inv", "sky130A")
        .expect_err("unqualified of_module must reject mutated checked interface");
    assert!(err.contains("interface_digest"), "{err}");

    let mutated_empty_field = OsString::from(format!(
        "checked||{}|{}|//pkg:inv",
        mutated_iface_path.display(),
        expected_path.display()
    ));
    let mut mutated_unqual =
        children_of_with_bindings(std::slice::from_ref(&child_arg), &[mutated_empty_field])
            .expect("empty-field mutated binding decoded");
    assert!(!mutated_unqual.has_field_bindings());
    let err = mutated_unqual
        .of_module("X1", "inv", "sky130A")
        .expect_err("empty-field checked binding must reject mutated checked interface");
    assert!(err.contains("interface_digest"), "{err}");

    // Count mismatch between --child-cells and --child-binding is refused.
    assert!(
        children_of_with_bindings(
            std::slice::from_ref(&child_arg),
            &[
                OsString::from("legacy|a|//x"),
                OsString::from("legacy|b|//y")
            ]
        )
        .is_err()
    );
    // Missing kind tag or empty target_label is refused.
    assert!(
        children_of_with_bindings(
            std::slice::from_ref(&child_arg),
            &[OsString::from("drawn|//pkg:inv")]
        )
        .is_err()
    );
    assert!(
        children_of_with_bindings(
            &[child_arg],
            &[OsString::from(format!(
                "checked||{}|{}|",
                iface_path.display(),
                expected_path.display()
            ))]
        )
        .is_err()
    );
}

#[test]
fn read_subcell_bindings_loads_directory_and_callee_flags_and_rejects_bad_inputs() {
    use buffa::{Message, MessageField};
    use physical_interface_rust_proto::ledare::{DrawingBindings, InterfaceIdentity};

    let at = directory("subcell_bindings_read");
    let make_bindings = |top: &str| {
        DrawingBindings {
            format_version: 1,
            identity: MessageField::some(InterfaceIdentity {
                top_cell: top.to_string(),
                pdk: "gf180mcuD".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }
        .encode_to_vec()
    };
    let make_subcell = |name: &str| Subcell {
        part: MessageField::some(Part {
            name: name.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let parse_with = |extra: &[&str]| {
        let mut argv: Vec<OsString> = vec![OsString::from("draw")];
        for flag in [
            "--block=b",
            "--variant=v",
            "--pdk=gf180mcuD",
            "--descriptors=d",
            "--pdks=gf180mcuD",
            "--parameters-text=pt",
            "--parameters=p",
            "--circuit-in=c",
            "--pdk-descriptor=pd",
        ] {
            argv.push(OsString::from(flag));
        }
        for flag in extra {
            argv.push(OsString::from(*flag));
        }
        draw_arguments::parse(&argv).expect("parsed")
    };

    let subcells = vec![make_subcell("alpha"), make_subcell("pair(side=left)")];

    // Omitting subcell bindings flags returns an empty map cleanly.
    let empty_args = parse_with(&[]);
    assert!(
        read_subcell_bindings(&empty_args, &subcells)
            .expect("empty")
            .is_empty()
    );

    // `--subcell-bindings=<dir>` reads `<dir>/<name>/drawing_bindings.binpb`,
    // including subcell names with keyword arguments containing `=`.
    let bindings_dir = at.join("level_1_bindings");
    for name in ["alpha", "pair(side=left)"] {
        let dir = bindings_dir.join(name);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("drawing_bindings.binpb"), make_bindings(name)).expect("write");
    }
    let dir_flag = format!("--subcell-bindings={}", bindings_dir.display());
    let dir_args = parse_with(&[&dir_flag]);
    let loaded = read_subcell_bindings(&dir_args, &subcells).expect("loaded dir");
    assert_eq!(loaded.len(), 2);
    assert_eq!(
        loaded["alpha"].identity.as_option().unwrap().top_cell,
        "alpha"
    );
    assert_eq!(
        loaded["pair(side=left)"]
            .identity
            .as_option()
            .unwrap()
            .top_cell,
        "pair(side=left)"
    );

    // `--callee-bindings=<name>|<path>` loads each named callee, preserving `=`
    // inside procedural keyword-argument subcell names.
    let alpha_path = bindings_dir.join("alpha/drawing_bindings.binpb");
    let kw_path = bindings_dir.join("pair(side=left)/drawing_bindings.binpb");
    let callee_a = format!("--callee-bindings=alpha|{}", alpha_path.display());
    let callee_kw = format!("--callee-bindings=pair(side=left)|{}", kw_path.display());
    let callee_args = parse_with(&["--part=outer.binpb", &callee_a, &callee_kw]);
    let loaded_callees = read_subcell_bindings(&callee_args, &subcells).expect("loaded callees");
    assert_eq!(loaded_callees.len(), 2);
    assert_eq!(
        loaded_callees["pair(side=left)"]
            .identity
            .as_option()
            .unwrap()
            .top_cell,
        "pair(side=left)"
    );

    // Malformed, unknown callee, and duplicate callee are refused.
    let bad_fmt = parse_with(&["--part=outer.binpb", "--callee-bindings=missing_bar"]);
    assert!(matches!(
        read_subcell_bindings(&bad_fmt, &subcells),
        Err(Failure::Refused(ref msg)) if msg.contains("<name>|<drawing_bindings.binpb>")
    ));
    let old_eq_fmt = format!("--callee-bindings=pair(side=left)={}", kw_path.display());
    let old_eq_args = parse_with(&["--part=outer.binpb", &old_eq_fmt]);
    assert!(matches!(
        read_subcell_bindings(&old_eq_args, &subcells),
        Err(Failure::Refused(ref msg)) if msg.contains("<name>|<drawing_bindings.binpb>")
    ));
    let unknown = format!("--callee-bindings=gamma|{}", alpha_path.display());
    let unknown_args = parse_with(&["--part=outer.binpb", &unknown]);
    assert!(matches!(
        read_subcell_bindings(&unknown_args, &subcells),
        Err(Failure::Refused(ref msg)) if msg.contains("unknown callee")
    ));
    let dup_args = parse_with(&["--part=outer.binpb", &callee_a, &callee_a]);
    assert!(matches!(
        read_subcell_bindings(&dup_args, &subcells),
        Err(Failure::Refused(ref msg)) if msg.contains("twice")
    ));
}
