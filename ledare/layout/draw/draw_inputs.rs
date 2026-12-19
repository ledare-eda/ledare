// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The drawing program's inputs, as stick_layout (draw_reference.py)
//! reads a `draw` step's (proposals/done/layout_in_rust.md, step 6): each file
//! that its command line names, read and decoded in the Python's order, and
//! each refusal in its words and of its kind, so that the program fails
//! where the Python's step failed, as it failed.
//!
//! A diagram's step reads its part, its diagram (a directory's derived
//! source), the header of its parameters' text, then requires the files
//! that it writes and the front end's, then reads its parameters' bytes,
//! the descriptors of the block's protos, its PDK's descriptor and its
//! circuit, whose blocks it makes (`Block.of_package`), its children's
//! cells and its subcells, then makes its layout, which validates the
//! PDK's rules (`Tech`), and reads the front end's declarations and
//! statements (`_placed`). A script's step reads its part, requires the
//! files that it reads and writes, then reads its children's cells and its
//! subcells, its parameters' header, its parameters, its PDK's descriptor
//! and its circuit, and makes its layout (`script_layout.drawn_all_from`),
//! then reads the declarations and the statements that the host wrote
//! (`script_layout.placed`).
//!
//! Paths are opened directly by `OsStr` without `pathlib` normalization,
//! directory entries are sorted by `OsStr`, non-UTF-8 paths are formatted with
//! lossy U+FFFD in messages only, and non-UTF-8 data arguments (`--block`,
//! `--variant`, `--pdk`, `--pdks`, `--child-cells` target) are refused as not
//! UTF-8.

use buffa::{MessageField, MessageName};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{FileDescriptorProto, FileDescriptorSet};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use circuit_rust_proto::ledare::{Instance, Module, Package, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use draw_arguments::{Arguments, written_alone};
use ledare_literals::quoted;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use physical_interface_rust_proto::ledare::{
    DrawingBindings, ExpectedInterfaceIdentity, PhysicalInterface,
};
use placement_rust_proto::ledare::rows::{Declarations, Subcell};
use statements_rust_proto::ledare::Statements;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Arc;
use tech::Tech;

#[cfg(test)]
#[path = "draw_inputs_tests.rs"]
mod tests;

// stick_layout's failures and what every step reads, which the program
// fails and reads as `stick_steps` does (stick/stick_failures.rs).
pub use stick_failures::{
    Failure, Raised, Source, decoded, diagram_of, os_unread, raised, read_bytes, unread,
};
use stick_failures::{decode, header, undecoded};

/// What the step read: its diagram or script, its subcell's part, its
/// parameters, of their message's full name, its PDK's rules, its circuit,
/// its children's cells, its subcells' parts and cells, sorted by name,
/// and the rows' declarations and the statements that they draw by, which
/// the front end or the host wrote.
pub struct Inputs {
    pub source: Source,
    pub part: Option<Part>,
    pub message: String,
    pub parameters: DynamicMessage,
    pub tech: Tech,
    pub package: Package,
    pub bindings: Option<SchematicBindings>,
    pub children: Children,
    pub subcells: Vec<Subcell>,
    pub declarations: Declarations,
    pub statements: Statements,
}

/// The value of `flag`, which the parser requires.
fn given<'a>(arguments: &'a Arguments, flag: &str) -> &'a OsStr {
    arguments.get(flag).unwrap_or_default()
}

/// The step's inputs, as `arguments` name them, read in the Python's order.
pub fn read(arguments: &Arguments) -> Result<Inputs, Failure> {
    if arguments.script() {
        return read_script(arguments);
    }
    let diagram = arguments.required(&["--diagram", "--pdk-descriptors", "--images"])?[0];
    let part = part_of(arguments)?;
    let source = Source::Diagram(diagram_of(diagram)?);
    let parameters_text = given(arguments, "--parameters-text");
    let message = header(parameters_text, &parameters_text.to_string_lossy())?;
    if part.is_some() {
        arguments.required(&["--rows", "--expanded", "--cells", "--drawing"])?;
        written_alone(arguments)?;
    } else {
        arguments.required(&[
            "--rows",
            "--expanded",
            "--gds",
            "--cells",
            "--drawing",
            "--drawn-circuit",
            "--circuit",
        ])?;
    }
    let front = arguments.required(&["--declarations", "--statements"])?;
    let (declarations, statements) = (front[0], front[1]);
    let parameters = parameters_of(arguments, &message)?;
    let pdk_path = given(arguments, "--pdk-descriptor");
    let pdk_bytes = read_bytes(pdk_path)?;
    let pdk: Pdk = decode(&pdk_bytes).map_err(|_| undecoded(pdk_path, Pdk::FULL_NAME))?;
    let package = package_of(arguments)?;
    let bindings = bindings_of(arguments)?;
    let mut children =
        children_of_with_bindings(arguments.child_cells(), arguments.all("--child-binding"))?;
    let subcells = subcells_given(arguments, part.as_ref())?;
    let tech = tech_of(arguments, pdk)?;
    let pdk_rules_digest = physical_interface::validate_pdk_descriptor(&pdk_bytes, tech.name())
        .map_err(|e| Failure::Refused(e.to_string()))?;
    children.set_pdk_rules_digest(pdk_rules_digest);
    let declarations = decoded(declarations)?;
    let statements = decoded(statements)?;
    Ok(Inputs {
        source,
        part,
        message,
        parameters,
        tech,
        package,
        bindings,
        children,
        subcells,
        declarations,
        statements,
    })
}

/// A script's step's inputs, as `_script` and `drawn_all_from` read them.
fn read_script(arguments: &Arguments) -> Result<Inputs, Failure> {
    let part = part_of(arguments)?;
    if part.is_some() {
        written_alone(arguments)?;
    }
    arguments.required(&[
        "--declarations",
        "--statements",
        "--rows",
        "--expanded",
        "--cells",
        "--drawing",
    ])?;
    if part.is_none() {
        arguments.required(&["--gds", "--drawn-circuit", "--circuit"])?;
    }
    let bindings = bindings_of(arguments)?;
    let mut children =
        children_of_with_bindings(arguments.child_cells(), arguments.all("--child-binding"))?;
    let subcells = subcells_given(arguments, part.as_ref())?;
    let parameters_text = given(arguments, "--parameters-text");
    let message = header(parameters_text, &parameters_text.to_string_lossy())?;
    let parameters = parameters_of(arguments, &message)?;
    let pdk_path = given(arguments, "--pdk-descriptor");
    let pdk_bytes = read_bytes(pdk_path)?;
    let pdk: Pdk = decode(&pdk_bytes).map_err(|_| undecoded(pdk_path, Pdk::FULL_NAME))?;
    let package = package_of(arguments)?;
    let tech = tech_of(arguments, pdk)?;
    let pdk_rules_digest = physical_interface::validate_pdk_descriptor(&pdk_bytes, tech.name())
        .map_err(|e| Failure::Refused(e.to_string()))?;
    children.set_pdk_rules_digest(pdk_rules_digest);
    let declarations = decoded(given(arguments, "--declarations"))?;
    let statements = decoded(given(arguments, "--statements"))?;
    Ok(Inputs {
        source: Source::Script(PathBuf::from(given(arguments, "--script"))),
        part,
        message,
        parameters,
        tech,
        package,
        bindings,
        children,
        subcells,
        declarations,
        statements,
    })
}

/// The subcell's part, `--part`, None for the block's own layout.
fn part_of(arguments: &Arguments) -> Result<Option<Part>, Failure> {
    arguments.get("--part").map(decoded).transpose()
}

/// The full name of each top-level message of `file`, as
/// `GetMessageClassesForFiles` keys it.
fn messages_of(file: &FileDescriptorProto) -> impl Iterator<Item = String> + '_ {
    let package = file.package.clone().unwrap_or_default();
    file.message_type.iter().map(move |message| {
        let name = message.name.clone().unwrap_or_default();
        if package.is_empty() {
            name
        } else {
            format!("{package}.{name}")
        }
    })
}

/// The parameters in binary, decoded as `message` by the descriptor set of
/// the block's protos (`diagram.parameters_of`): the parameters' bytes read
/// first, then the set, each file of it once, the last of a name in the
/// first's place, as a dict keeps it; refused where none of its files has
/// such a top-level message, as `GetMessages` gives no other.
fn parameters_of(arguments: &Arguments, message: &str) -> Result<DynamicMessage, Failure> {
    let parameters = given(arguments, "--parameters");
    let data = read_bytes(parameters)?;
    let descriptors = given(arguments, "--descriptors");
    let set: FileDescriptorSet = decode(&read_bytes(descriptors)?)
        .map_err(|_| undecoded(descriptors, FileDescriptorSet::FULL_NAME))?;
    let mut names: Vec<String> = Vec::new();
    let mut files: HashMap<String, FileDescriptorProto> = HashMap::new();
    for file in set.file {
        let name = file.name.clone().unwrap_or_default();
        if !files.contains_key(&name) {
            names.push(name.clone());
        }
        files.insert(name, file);
    }
    let unique: Vec<FileDescriptorProto> =
        names.iter().filter_map(|name| files.remove(name)).collect();
    added_in_order(&unique).map_err(|(class, detail)| unread(descriptors, class, detail))?;
    let known = unique
        .iter()
        .flat_map(messages_of)
        .any(|name| name == message);
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: unique,
        ..Default::default()
    })
    .map_err(|error| unread(descriptors, "TypeError", error))?;
    if !known {
        return Err(Failure::Refused(format!(
            "{} has no message {message}",
            descriptors.to_string_lossy()
        )));
    }
    let Some(mut found) = DynamicMessage::new_by_name(Arc::new(pool), message) else {
        return Err(Failure::Refused(format!(
            "{} has no message {message}",
            descriptors.to_string_lossy()
        )));
    };
    found
        .merge_with_options(&data, &build_decode::options())
        .map_err(|_| undecoded(parameters, message))?;
    Ok(found)
}

/// How many files within files' imports the program adds of a descriptor
/// set: `GetMessages` added a file's imports first by recursing, a frame
/// each, to its recursion limit of 1,000 frames, so that a chain of imports
/// past about 990 ended it in a RecursionError. The program refuses one
/// past this many, fewer, as no set's imports chain so deep.
const IMPORTS: usize = 300;

/// The files of a descriptor set, each once, added to a pool in the order
/// that `message_factory.GetMessages` added them: the last of the files not
/// yet added, each of its imports among the files added first, at any
/// depth, a file taken from the files before its imports are, so that a
/// cycle of imports ends; each added only where every file that it imports
/// was, which upb's pool needs and buffa's needs only of the types that it
/// names. The class and the words of what ended the Python: a TypeError
/// naming the first file whose import wasn't added, a RecursionError past
/// `IMPORTS`. Its own stack, the files found by their names.
fn added_in_order(files: &[FileDescriptorProto]) -> Result<(), (&'static str, String)> {
    fn name(file: &FileDescriptorProto) -> &str {
        file.name.as_deref().unwrap_or_default()
    }
    let at: HashMap<&str, usize> = files
        .iter()
        .enumerate()
        .map(|(at, file)| (name(file), at))
        .collect();
    let mut taken = vec![false; files.len()];
    let mut added: HashSet<&str> = HashSet::new();
    // The files not taken, the last first, as `dict.popitem` takes them.
    let mut last = files.len();
    loop {
        while last > 0 && taken[last - 1] {
            last -= 1;
        }
        let Some(first) = last.checked_sub(1) else {
            return Ok(());
        };
        taken[first] = true;
        let mut stack: Vec<(usize, usize)> = vec![(first, 0)];
        while let Some(frame) = stack.last_mut() {
            let (file, next) = *frame;
            let imports = &files[file].dependency;
            if let Some(import) = imports.get(next) {
                frame.1 += 1;
                if let Some(&import) = at.get(import.as_str())
                    && !taken[import]
                {
                    taken[import] = true;
                    if stack.len() >= IMPORTS {
                        return Err(("RecursionError", RECURSION.to_string()));
                    }
                    stack.push((import, 0));
                }
                continue;
            }
            if let Some(missing) = imports
                .iter()
                .find(|import| !added.contains(import.as_str()))
            {
                return Err((
                    "TypeError",
                    format!(
                        "Couldn't build proto file into descriptor pool: Depends on file {}, \
                         but it has not been loaded",
                        quoted(missing)
                    ),
                ));
            }
            added.insert(name(&files[file]));
            stack.pop();
        }
    }
}

/// The words of Python's RecursionError, which the program says where it
/// refuses what nests past its bounds as Python's recursion did.
const RECURSION: &str = "maximum recursion depth exceeded";

/// The circuit, `--circuit-in`, whose blocks Python made of it before the
/// layout (`blocks_of`).
fn package_of(arguments: &Arguments) -> Result<Package, Failure> {
    let path = given(arguments, "--circuit-in");
    let package: Package = decoded(path)?;
    blocks_of(&package).map_err(|(class, detail)| unread(path, class, detail))?;
    Ok(package)
}

/// How many blocks within blocks the program makes of a circuit: Python's
/// `Block.of_package` recursed two frames a level, to its recursion limit of
/// 1,000 frames, so that a circuit nested past about 490 levels ended it in
/// a RecursionError. The program refuses one past this many, fewer, as no
/// circuit nests so deep.
const LEVELS: usize = 300;

#[cfg(test)]
thread_local! {
    /// The modules that the closures have read on this thread, which a
    /// test counts.
    static CLOSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The instances of `module`, as `module.netlist.instances` reads them,
/// none where its body is another.
fn instances(module: &Module) -> &[Instance] {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => &netlist.instances,
        _ => &[],
    }
}

/// The blocks of `package`, as `Block.of_package` made them, in its order:
/// its top module, the first of its name (`next`), then each instance's
/// module, the last of its name, each made once, its closure in the package
/// first (`canonical.closure`), at any depth. The class and the words of
/// what ended the Python: a StopIteration where the top isn't there; a
/// KeyError naming the first module that a closure lacks, as its own
/// stack finds it; a RecursionError where a block places itself, at any
/// depth, or they nest past `LEVELS`. It walks on stacks of its own,
/// reading each module's instances once: a closure doesn't read a module
/// that an earlier one found whole, all of whose modules are there.
fn blocks_of(package: &Package) -> Result<(), (&'static str, String)> {
    let Some(top) = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
    else {
        // `next` of no module, a StopIteration of no words.
        return Err(("StopIteration", String::new()));
    };
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    // The modules whose closures were found whole, the blocks made, and
    // those being made.
    let mut whole: HashSet<&str> = HashSet::new();
    let mut made: HashSet<&str> = HashSet::new();
    let mut open: HashSet<&str> = HashSet::new();
    let mut stack: Vec<(&[Instance], usize, Option<&str>)> = vec![(instances(top), 0, None)];
    while let Some(frame) = stack.last_mut() {
        let (placed, next, name) = *frame;
        let Some(instance) = placed.get(next) else {
            if let Some(name) = name {
                open.remove(name);
                made.insert(name);
            }
            stack.pop();
            continue;
        };
        frame.1 += 1;
        let module = instance.module.as_str();
        if made.contains(module) {
            continue;
        }
        if open.contains(module) {
            return Err(("RecursionError", RECURSION.to_string()));
        }
        // `canonical.closure`: the modules that `module` places, at any
        // depth, from a stack, each once.
        let mut found: HashSet<&str> = HashSet::new();
        let mut pending = vec![module];
        while let Some(current) = pending.pop() {
            if found.contains(current) || whole.contains(current) {
                continue;
            }
            let Some(&placed) = modules.get(current) else {
                return Err(("KeyError", format!("no module named {}", quoted(current))));
            };
            #[cfg(test)]
            CLOSED.with(|closed| closed.set(closed.get() + 1));
            found.insert(current);
            pending.extend(
                instances(placed)
                    .iter()
                    .map(|instance| instance.module.as_str()),
            );
        }
        whole.extend(found);
        if stack.len() > LEVELS {
            return Err(("RecursionError", RECURSION.to_string()));
        }
        open.insert(module);
        let Some(&placed) = modules.get(module) else {
            return Err(("KeyError", format!("no module named {}", quoted(module))));
        };
        stack.push((instances(placed), 0, Some(module)));
    }
    Ok(())
}

/// The PDK's rules, as `Layout` made them of its descriptor (`Tech`): a
/// `TechError` refused in its words, as `Layout` raised it as a
/// LayoutError; any other ended the Python in a traceback.
fn tech_of(arguments: &Arguments, pdk: Pdk) -> Result<Tech, Failure> {
    Tech::new(pdk).map_err(|error| match error.class() {
        tech::Class::TechError => Failure::Refused(error.to_string()),
        class => unread(given(arguments, "--pdk-descriptor"), class.name(), error),
    })
}

/// `given` split at its first bar, as `str.partition("|")`: what comes
/// before it and after it, where it has one and both are something.
fn barred(given: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = given.iter().position(|&byte| byte == b'|')?;
    split_at_bar(given, at)
}

/// `given` split at its last `|`, as Python's `rpartition`: None where it
/// has none, or nothing on either side.
fn last_barred(given: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = given.iter().rposition(|&byte| byte == b'|')?;
    split_at_bar(given, at)
}

/// `given` split around its `|` at `at`: None where either side is empty.
fn split_at_bar(given: &[u8], at: usize) -> Option<(&[u8], &[u8])> {
    let (before, after) = (&given[..at], &given[at + 1..]);
    (!before.is_empty() && !after.is_empty()).then_some((before, after))
}

/// Optional span-free schematic instance bindings (`--schematic-bindings`),
/// validated on read when supplied.
fn bindings_of(arguments: &Arguments) -> Result<Option<SchematicBindings>, Failure> {
    arguments
        .get("--schematic-bindings")
        .map(decoded)
        .transpose()
}

/// The children's cells that `--child-cells` arguments give, each
/// "<target>|<path>", optionally paired with `--child-binding` arguments, each
/// "legacy|<field>|<target_label>" (legacy child) or
/// "checked|<field>|<interface_path>|<expected_identity_path>|<target_label>"
/// (checked child). Keeping `target_label` last lets diagnostic labels contain
/// `|` unambiguously.
pub fn children_of(arguments: &[OsString]) -> Result<Children, Failure> {
    children_of_with_bindings(arguments, &[])
}

/// Decodes `--child-cells` alongside optional `--child-binding` arguments so
/// each child preserves its distinct
/// `(field, target_label, PhysicalInterface, ExpectedInterfaceIdentity)`
/// binding while sharing parsed [`Tree`] geometry across identical libraries.
pub fn children_of_with_bindings(
    arguments: &[OsString],
    bindings: &[OsString],
) -> Result<Children, Failure> {
    let mut parsed_bindings: Vec<Option<ChildBinding>> = Vec::with_capacity(bindings.len());
    for binding_arg in bindings {
        let raw = binding_arg.as_bytes();
        let bad_format = || {
            Failure::Refused(format!(
                "--child-binding={}: give legacy|<field>|<target_label> or \
                 checked|<field>|<interface>|<expected_identity>|<target_label>",
                binding_arg.to_string_lossy()
            ))
        };
        if let Some(rest) = raw.strip_prefix(b"legacy|") {
            let parts: Vec<&[u8]> = rest.splitn(2, |&b| b == b'|').collect();
            let [field_bytes, target_bytes] = parts.as_slice() else {
                return Err(bad_format());
            };
            if target_bytes.is_empty() {
                return Err(bad_format());
            }
            let field = std::str::from_utf8(field_bytes)
                .map_err(|_| Failure::Unread("--child-binding field is not UTF-8".to_string()))?;
            let target_label = std::str::from_utf8(target_bytes).map_err(|_| {
                Failure::Unread("--child-binding target_label is not UTF-8".to_string())
            })?;
            if field.is_empty() {
                // Explicit unbound sentinel for an unplaced extra library in mixed ChildCells.
                parsed_bindings.push(None);
            } else {
                parsed_bindings.push(Some(ChildBinding {
                    field: field.to_string(),
                    target_label: target_label.to_string(),
                    interface: None,
                    expected: None,
                }));
            }
        } else if let Some(rest) = raw.strip_prefix(b"checked|") {
            let parts: Vec<&[u8]> = rest.splitn(4, |&b| b == b'|').collect();
            let [field_bytes, iface_bytes, expected_bytes, target_bytes] = parts.as_slice() else {
                return Err(bad_format());
            };
            if iface_bytes.is_empty() || expected_bytes.is_empty() || target_bytes.is_empty() {
                return Err(bad_format());
            }
            let field = std::str::from_utf8(field_bytes)
                .map_err(|_| Failure::Unread("--child-binding field is not UTF-8".to_string()))?;
            let target_label = std::str::from_utf8(target_bytes).map_err(|_| {
                Failure::Unread("--child-binding target_label is not UTF-8".to_string())
            })?;
            let iface: PhysicalInterface = decoded(OsStr::from_bytes(iface_bytes))?;
            let expected: ExpectedInterfaceIdentity = decoded(OsStr::from_bytes(expected_bytes))?;
            parsed_bindings.push(Some(ChildBinding {
                field: field.to_string(),
                target_label: target_label.to_string(),
                interface: Some(iface),
                expected: Some(expected),
            }));
        } else {
            return Err(bad_format());
        }
    }

    if !parsed_bindings.is_empty() && parsed_bindings.len() != arguments.len() {
        return Err(Failure::Refused(format!(
            "--child-binding count ({}) does not match --child-cells count ({})",
            parsed_bindings.len(),
            arguments.len()
        )));
    }

    let mut found = Vec::with_capacity(arguments.len());
    for (idx, argument) in arguments.iter().enumerate() {
        let Some((target, path)) = last_barred(argument.as_bytes()) else {
            return Err(Failure::Refused(format!(
                "--child-cells={}: give a child's target and its cells, <target>|<path>",
                argument.to_string_lossy()
            )));
        };
        let target = std::str::from_utf8(target)
            .map_err(|_| Failure::Unread("--child-cells target is not UTF-8".to_string()))?;
        let path = OsStr::from_bytes(path);
        let bytes = read_bytes(path)?;
        let library =
            Tree::decoded(&bytes).map_err(|refusal| unread(path, "DecodeError", refusal))?;
        if let Some(words) = subcells_held(argument, &library) {
            return Err(Failure::Refused(words));
        }
        let source = format!("{target}'s layout");
        if let Some(Some(binding)) = parsed_bindings.get(idx) {
            found.push(Child::with_binding(library, bytes, source, binding.clone()));
        } else {
            found.push(Child::new(library, bytes, source));
        }
    }
    Ok(Children::new(found))
}

/// The refusal of a child's cells, given by `argument`, that hold a
/// subcell's cell, `library`'s, as draw_reference.py's `children_of` refuses
/// them: a child's own layout flattens its subcells, so that no child's
/// cells hold one, and the Python would take the cell for a subcell of the
/// layout's own (`_flattened`), naming its nets as its placer's. None where
/// none is.
fn subcells_held(argument: &OsStr, library: &Library) -> Option<String> {
    use cell_rust_proto::ledare::cell;
    let held: Vec<&str> = library
        .cells
        .iter()
        .filter(|c| matches!(&c.body, Some(cell::Body::Geometry(g)) if g.subcell))
        .map(|c| c.name.as_str())
        .collect();
    (!held.is_empty()).then(|| {
        format!(
            "--child-cells={}: its cells hold a subcell's cell, {}, which a child's own layout \
             flattens: give the cells that the child's layout drew",
            argument.to_string_lossy(),
            held.join(", ")
        )
    })
}

/// The subcells that the step is given, their parts and cells
/// (`_subcells_given`): the block's own layout's, of the directories of
/// level 1's parts and of their cells, given together (`diagram.subcells`),
/// or a subcell's callees, a `--callee` each (`diagram.callees`), which must
/// be those that its part names.
fn subcells_given(arguments: &Arguments, part: Option<&Part>) -> Result<Vec<Subcell>, Failure> {
    let directories = (
        arguments.get("--subcells"),
        arguments.get("--subcell-cells"),
    );
    let subcells = match directories {
        (Some(directory), Some(cells)) => subcells_of(directory, cells)?,
        (None, None) => callees_of(arguments.callees())?,
        _ => {
            return Err(Failure::Exit(
                "stick_layout draw: give --subcells and --subcell-cells together".to_string(),
            ));
        }
    };
    if let Some(part) = part {
        let given: Vec<&str> = subcells.iter().map(name_of).collect();
        let named: Vec<&str> = part.subcells.iter().map(String::as_str).collect();
        if given != named {
            let listed = |names: &[&str]| {
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            };
            return Err(Failure::Exit(format!(
                "stick_layout draw: the subcell {} calls {}, whose parts and cells are given a \
                 --callee each, but those given are of {}",
                part.name,
                listed(&named),
                listed(&given)
            )));
        }
    }
    Ok(subcells)
}

fn name_of(subcell: &Subcell) -> &str {
    subcell
        .part
        .as_option()
        .map(|part| part.name.as_str())
        .unwrap_or_default()
}

fn subcell(part: Part, cells: Library) -> Subcell {
    Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(cells),
        ..Default::default()
    }
}

/// The subcells that a subcell calls, each "<part.binpb>|<cells.binpb>",
/// sorted by name (`diagram.callees`): an argument of no part or no cells
/// refused in its words.
fn callees_of(arguments: &[OsString]) -> Result<Vec<Subcell>, Failure> {
    let mut found = Vec::with_capacity(arguments.len());
    for argument in arguments {
        let Some((part, cells)) = barred(argument.as_bytes()) else {
            return Err(Failure::Refused(format!(
                "--callee={}: give a callee's part and its cells, <part>|<cells>",
                argument.to_string_lossy()
            )));
        };
        found.push(subcell(
            decoded(OsStr::from_bytes(part))?,
            decoded(OsStr::from_bytes(cells))?,
        ));
    }
    // Stable, by the parts' names' UTF-8 order.
    found.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    Ok(found)
}

/// The subcells that `stick_declarations` wrote in `directory`, each of
/// `level_1/<def>/`, its part with the cells that its own drawing drew,
/// `cells`' `<def>/cells.binpb`, directory entries sorted by `OsStr` and
/// returned sorted by name: none where `level_1` isn't there; a part not
/// named after its directory refused in its words.
fn subcells_of(directory: &OsStr, cells: &OsStr) -> Result<Vec<Subcell>, Failure> {
    let level = PathBuf::from(directory).join("level_1");
    if !level.is_dir() {
        return Ok(Vec::new());
    }
    let unlisted = |error: std::io::Error| os_unread(level.as_os_str(), level.as_os_str(), &error);
    let mut entries: Vec<OsString> = std::fs::read_dir(&level)
        .map_err(unlisted)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<Result<_, _>>()
        .map_err(unlisted)?;
    entries.sort();
    let mut found = Vec::new();
    for name in entries {
        let at = level.join(&name);
        let part: Part = decoded(at.join("part.binpb").as_os_str())?;
        if part.name.as_bytes() != name.as_bytes() {
            return Err(Failure::Refused(format!(
                "{}: the part of {}, in {}'s directory",
                at.as_os_str().to_string_lossy(),
                quoted(&part.name),
                name.to_string_lossy()
            )));
        }
        let library = decoded(
            PathBuf::from(cells)
                .join(&name)
                .join("cells.binpb")
                .as_os_str(),
        )?;
        found.push(subcell(part, library));
    }
    found.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    Ok(found)
}

/// Reads optional subcell `DrawingBindings` supplied via `--subcell-bindings`
/// (directory containing `<subcell_name>/drawing_bindings.binpb` for each
/// level-1 subcell) or `--callee-bindings=<name>=<path>` (repeatable for
/// nested subcells).
///
/// Returns an empty map when neither flag is supplied so callers and direct
/// unit tests that omit subcell bindings remain compatible.
pub fn read_subcell_bindings(
    arguments: &Arguments,
    subcells: &[Subcell],
) -> Result<HashMap<String, DrawingBindings>, Failure> {
    let known: HashSet<&str> = subcells.iter().map(name_of).collect();
    let mut found: HashMap<String, DrawingBindings> = HashMap::new();
    if let Some(dir) = arguments.get("--subcell-bindings") {
        let base = PathBuf::from(dir);
        for subcell in subcells {
            let name = name_of(subcell);
            let path = base.join(name).join("drawing_bindings.binpb");
            let bindings: DrawingBindings = decoded(path.as_os_str())?;
            found.insert(name.to_string(), bindings);
        }
        return Ok(found);
    }
    for arg in arguments.all("--callee-bindings") {
        let bytes = arg.as_bytes();
        let Some(eq) = bytes.iter().position(|&b| b == b'=') else {
            return Err(Failure::Refused(format!(
                "--callee-bindings={}: give <name>=<drawing_bindings.binpb>",
                arg.to_string_lossy()
            )));
        };
        let name_bytes = &bytes[..eq];
        let path_bytes = &bytes[eq + 1..];
        if name_bytes.is_empty() || path_bytes.is_empty() {
            return Err(Failure::Refused(format!(
                "--callee-bindings={}: give <name>=<drawing_bindings.binpb>",
                arg.to_string_lossy()
            )));
        }
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| Failure::Unread("--callee-bindings name is not UTF-8".to_string()))?;
        if !known.contains(name) {
            return Err(Failure::Refused(format!(
                "--callee-bindings={}: unknown callee {}",
                arg.to_string_lossy(),
                quoted(name)
            )));
        }
        if found.contains_key(name) {
            return Err(Failure::Refused(format!(
                "--callee-bindings gives callee {} twice",
                quoted(name)
            )));
        }
        let bindings: DrawingBindings = decoded(OsStr::from_bytes(path_bytes))?;
        found.insert(name.to_string(), bindings);
    }
    Ok(found)
}
