//! The drawing program's inputs, as ledare/layout/stick/stick_layout.py
//! reads a `draw` step's (proposals/layout_in_rust.md, step 6): each file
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
//! Each path is opened as `pathlib` holds it (`python_text::path`), and
//! each written as the Python wrote it, a `Path`'s as `pathlib` writes it,
//! each byte of no UTF-8 as its lone surrogate.

use buffa::{DecodeOptions, Message, MessageField, MessageName};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{FileDescriptorProto, FileDescriptorSet};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{Instance, Module, Package, module};
use draw_arguments::{Arguments, Refused, written_alone};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{Declarations, Subcell};
use python_text::{decode_error, path as python_path, printed, printed_os, repr};
use statements_rust_proto::ledare::Statements;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tech::Tech;

#[cfg(test)]
#[path = "draw_inputs_tests.rs"]
mod tests;

/// Why the program doesn't draw, as the Python's step failed: its
/// `SystemExit`, whose words it printed alone; a ValueError or a
/// LayoutError, which its `main` printed after its banner; or an error that
/// it didn't catch, which ended it with a traceback, here the input that
/// failed, the error's class and its words, each part apart (`Raised`) or,
/// of an error that no part names, its words whole (`Unread`). Each exits 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Exit(String),
    Refused(String),
    Unread(String),
    Raised(Box<Raised>),
}

/// An error that the Python's step didn't catch, each part apart, as a
/// caller in a tool's process raises it again (draw_failure.proto, Sol's
/// review of !1379): what it failed of, `at`, the input's path as
/// `pathlib` holds it or the program's; its class, as Python names it; its
/// words, as its `str()` gives them, a KeyError's its key's repr; and an
/// OSError's errno, strerror and filename, as `open` raised it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Raised {
    pub at: Vec<u8>,
    pub class: String,
    pub words: String,
    pub errno: Option<i32>,
    pub strerror: Option<String>,
    pub filename: Option<Vec<u8>>,
}

impl Failure {
    /// Its words, as the program prints them: a SystemExit's alone, a
    /// refusal's without the banner, and a raised error's after `draw: `.
    pub fn said(&self) -> String {
        match self {
            Failure::Exit(words) | Failure::Refused(words) | Failure::Unread(words) => {
                words.clone()
            }
            Failure::Raised(raised) => raised.said(),
        }
    }
}

impl Raised {
    /// The error of `class` and `words` of what it failed of, `at`.
    pub fn new(at: impl Into<Vec<u8>>, class: impl Into<String>, words: impl Into<String>) -> Self {
        Raised {
            at: at.into(),
            class: class.into(),
            words: words.into(),
            ..Raised::default()
        }
    }

    /// Its words as the step's traceback ended, which the program prints:
    /// `<at>: <class>: <str()>`, or `<class>: <str()>` of no `at`.
    pub fn said(&self) -> String {
        if self.at.is_empty() {
            return format!("{}: {}", self.class, self.words);
        }
        format!("{}: {}: {}", printed(&self.at), self.class, self.words)
    }
}

/// The error of `class` and `words` that the Python's step raised of
/// what it failed of, `at`, and didn't catch: a traceback, which a caller
/// in a tool's process raises again of its class (Sol's second re-check of
/// !1379).
pub fn raised(
    at: impl Into<Vec<u8>>,
    class: impl Into<String>,
    words: impl Into<String>,
) -> Failure {
    Failure::Raised(Box::new(Raised::new(at, class, words)))
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Failure {
        match refused {
            Refused::Usage(words) | Refused::Step(words) | Refused::Exit(words) => {
                Failure::Exit(words)
            }
        }
    }
}

/// The input `given` that ended the Python in a traceback of `class`: its
/// path, as `pathlib` holds it, the class and its words, `detail`, as the
/// error's `str()` gives them: a KeyError's the repr of the words that it
/// was made of, as `KeyError(words)` gives its key's.
pub fn unread(given: &OsStr, class: &str, detail: impl std::fmt::Display) -> Failure {
    let detail = detail.to_string();
    let words = if class == "KeyError" {
        repr(detail.as_bytes())
    } else {
        detail
    };
    Failure::Raised(Box::new(Raised::new(
        python_path(given).as_bytes(),
        class,
        words,
    )))
}

/// The input `given` that ended the Python in an OSError of `error`, at the
/// file `path`: of its class by its errno, in its words, `[Errno <n>]
/// <strerror>: '<path>'`, its path as `pathlib` holds it; and of a file
/// that the step writes, `given` and `path` both its flag's.
pub fn os_unread(given: &OsStr, path: &OsStr, error: &std::io::Error) -> Failure {
    let named = python_path(path);
    let Some(errno) = error.raw_os_error() else {
        return unread(given, os_error(error), error);
    };
    let said = std::io::Error::from_raw_os_error(errno).to_string();
    let strerror = said
        .strip_suffix(&format!(" (os error {errno})"))
        .unwrap_or(&said)
        .to_string();
    Failure::Raised(Box::new(Raised {
        errno: Some(errno),
        filename: Some(named.as_bytes().to_vec()),
        words: format!("[Errno {errno}] {strerror}: {}", repr(named.as_bytes())),
        strerror: Some(strerror),
        ..Raised::new(python_path(given).as_bytes(), os_error(error), "")
    }))
}

/// The diagram, or the script, that the step draws from: its file, a
/// directory's derived source for the block's own layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Diagram(PathBuf),
    Script(PathBuf),
}

impl Source {
    /// Its path, as `pathlib` holds it.
    pub fn path(&self) -> &Path {
        match self {
            Source::Diagram(path) | Source::Script(path) => path,
        }
    }

    /// Its file's name, as `Path.name` gives it.
    pub fn name(&self) -> String {
        printed_os(&python_text::name(self.path().as_os_str()))
    }

    /// What it is, in an error's words.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Diagram(_) => "stick diagram",
            Source::Script(_) => "procedural layout",
        }
    }
}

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
    pub children: Children,
    pub subcells: Vec<Subcell>,
    pub declarations: Declarations,
    pub statements: Statements,
}

/// The class of the OSError that Python raised of `error`, by its errno.
fn os_error(error: &std::io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(2) => "FileNotFoundError",
        Some(20) => "NotADirectoryError",
        Some(21) => "IsADirectoryError",
        Some(1 | 13) => "PermissionError",
        _ => "OSError",
    }
}

/// The bytes of the file `given`, `Path(given).read_bytes()`.
pub fn read_bytes(given: &OsStr) -> Result<Vec<u8>, Failure> {
    std::fs::read(python_path(given)).map_err(|error| os_unread(given, given, &error))
}

/// `bytes` decoded as protobuf decodes them, to its depth, with no bound
/// of buffa's own on their unknown fields or elements (as `Tree::decoded`).
fn decode<M: Message>(bytes: &[u8]) -> Result<M, buffa::DecodeError> {
    DecodeOptions::new()
        .with_recursion_limit(100)
        .with_unknown_field_limit(usize::MAX)
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
}

/// The message in the file `given`, `M.FromString(Path(given).read_bytes())`:
/// refused in protobuf's DecodeError's words, of the message's type.
pub fn decoded<M: Message + MessageName>(given: &OsStr) -> Result<M, Failure> {
    decode(&read_bytes(given)?).map_err(|_| undecoded(given, M::FULL_NAME))
}

/// The input `given` that protobuf refused to decode as the message `name`,
/// in its DecodeError's words.
fn undecoded(given: &OsStr, name: &str) -> Failure {
    unread(
        given,
        "DecodeError",
        format!("Error parsing message with type '{name}'"),
    )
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
    let message = header(parameters_text, &printed_os(parameters_text))?;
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
    let pdk = decoded(given(arguments, "--pdk-descriptor"))?;
    let package = package_of(arguments)?;
    let children = children_of(arguments.child_cells())?;
    let subcells = subcells_given(arguments, part.as_ref())?;
    let tech = tech_of(arguments, pdk)?;
    let declarations = decoded(declarations)?;
    let statements = decoded(statements)?;
    Ok(Inputs {
        source,
        part,
        message,
        parameters,
        tech,
        package,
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
    let children = children_of(arguments.child_cells())?;
    let subcells = subcells_given(arguments, part.as_ref())?;
    // `str(parameters_text)`, a Path's, as `pathlib` writes it.
    let parameters_text = given(arguments, "--parameters-text");
    let message = header(parameters_text, &printed_os(&python_path(parameters_text)))?;
    let parameters = parameters_of(arguments, &message)?;
    let pdk = decoded(given(arguments, "--pdk-descriptor"))?;
    let package = package_of(arguments)?;
    let tech = tech_of(arguments, pdk)?;
    let declarations = decoded(given(arguments, "--declarations"))?;
    let statements = decoded(given(arguments, "--statements"))?;
    Ok(Inputs {
        source: Source::Script(PathBuf::from(python_path(given(arguments, "--script")))),
        part,
        message,
        parameters,
        tech,
        package,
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

/// The diagram that `--diagram` names: the file, or, of the block's own
/// layout, the directory of its derived source, which holds it alone
/// (`diagram.derived_source`): its one file, of the directory's entries
/// sorted; a directory of more or none refused in its words, which the
/// Python's `main` named again in its handler and so ended in a
/// traceback.
pub fn diagram_of(given: &OsStr) -> Result<PathBuf, Failure> {
    let at = PathBuf::from(python_path(given));
    if !at.is_dir() {
        return Ok(at);
    }
    let unlisted = |error: std::io::Error| os_unread(given, given, &error);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&at)
        .map_err(unlisted)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(unlisted)?;
    // Sorted as `sorted` sorts Paths: by their parts' strs, whose bytes'
    // order, of one directory's names, is theirs.
    found.sort();
    if found.len() != 1 {
        return Err(unread(
            given,
            "ValueError",
            format!(
                "{}: the block's own layout's derived source is its one file, not {}",
                printed_os(&python_path(given)),
                found.len()
            ),
        ));
    }
    Ok(found.remove(0))
}

/// The full name of the parameters' message, from the header of their
/// text, the file `given`, which `named` names in a refusal
/// (`diagram.message_of`): refused where the text isn't UTF-8, in the
/// UnicodeDecodeError's words, or has no header.
fn header(given: &OsStr, named: &str) -> Result<String, Failure> {
    let bytes = read_bytes(given)?;
    if let Some(words) = decode_error(&bytes) {
        return Err(Failure::Refused(words));
    }
    let text = String::from_utf8(bytes).map_err(|error| unread(given, "ValueError", error))?;
    stated_parameters::message_of(&text, named).map_err(Failure::Refused)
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
            printed_os(&python_path(descriptors))
        )));
    }
    let Some(mut found) = DynamicMessage::new_by_name(Arc::new(pool), message) else {
        return Err(Failure::Refused(format!(
            "{} has no message {message}",
            printed_os(&python_path(descriptors))
        )));
    };
    found
        .merge(&data)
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
                        repr(missing.as_bytes())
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
                return Err((
                    "KeyError",
                    format!("no module named {}", repr(current.as_bytes())),
                ));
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
            return Err((
                "KeyError",
                format!("no module named {}", repr(module.as_bytes())),
            ));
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

/// The children's cells that `--child-cells` arguments give, each
/// "<target>|<path>", the child's target and the library that its own
/// layout action drew, each from "<target>'s layout" (`children_of`), split
/// at its last `|`, as a target may hold one, a child's drawn in a tool's
/// process named by its source, and no path that the build gives does
/// (Sol's review of !1379): an argument of no target or no path refused in
/// its words. Each library is
/// decoded, as `Library.FromString` decoded it; its tree is made when a row
/// first places it.
pub fn children_of(arguments: &[OsString]) -> Result<Children, Failure> {
    let mut found = Vec::with_capacity(arguments.len());
    for argument in arguments {
        let Some((target, path)) = last_barred(argument.as_bytes()) else {
            return Err(Failure::Refused(format!(
                "--child-cells={}: give a child's target and its cells, <target>|<path>",
                printed(argument.as_bytes())
            )));
        };
        let path = OsStr::from_bytes(path);
        let bytes = read_bytes(path)?;
        let library =
            Tree::decoded(&bytes).map_err(|refusal| unread(path, "DecodeError", refusal))?;
        if let Some(words) = subcells_held(argument.as_bytes(), &library) {
            return Err(Failure::Refused(words));
        }
        found.push(Child::new(library, bytes, [target, b"'s layout"].concat()));
    }
    Ok(Children::new(found))
}

/// The refusal of a child's cells, given by `argument`, that hold a
/// subcell's cell, `library`'s, as draw_reference.py's `children_of` refuses
/// them: a child's own layout flattens its subcells, so that no child's
/// cells hold one, and the Python would take the cell for a subcell of the
/// layout's own (`_flattened`), naming its nets as its placer's. None where
/// none is.
fn subcells_held(argument: &[u8], library: &Library) -> Option<String> {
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
            printed(argument),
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
                printed(argument.as_bytes())
            )));
        };
        found.push(subcell(
            decoded(OsStr::from_bytes(part))?,
            decoded(OsStr::from_bytes(cells))?,
        ));
    }
    // Stable, as Python's `sorted`, by the parts' names' code points, which
    // their UTF-8's bytes' order is.
    found.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    Ok(found)
}

/// `directory` joined with `names`, as `pathlib`'s `/` joins them: of no
/// parts, `.`, the names alone.
fn joined(directory: &OsStr, names: &[&[u8]]) -> OsString {
    let mut written = python_path(directory).into_vec();
    if written == b"." {
        written.clear();
    }
    for name in names {
        if !written.is_empty() && written != b"/" && written != b"//" {
            written.push(b'/');
        }
        written.extend_from_slice(name);
    }
    OsString::from_vec(written)
}

/// The subcells that `stick_declarations` wrote in `directory`, each of
/// `level_1/<def>/`, its part with the cells that its own drawing drew,
/// `cells`' `<def>/cells.binpb`, in the directory's order, then sorted by
/// name (`diagram.subcells`): none where `level_1` isn't there; a part not
/// named after its directory refused in its words.
fn subcells_of(directory: &OsStr, cells: &OsStr) -> Result<Vec<Subcell>, Failure> {
    let level = joined(directory, &[b"level_1"]);
    if !Path::new(&level).is_dir() {
        return Ok(Vec::new());
    }
    let unlisted = |error: std::io::Error| os_unread(&level, &level, &error);
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&level).map_err(unlisted)? {
        let name = entry.map_err(unlisted)?.file_name();
        let at = joined(&level, &[name.as_bytes()]);
        let part: Part = decoded(&joined(&at, &[b"part.binpb"]))?;
        if part.name.as_bytes() != name.as_bytes() {
            return Err(Failure::Refused(format!(
                "{}: the part of {}, in {}'s directory",
                printed_os(&at),
                repr(part.name.as_bytes()),
                printed_os(&name)
            )));
        }
        let library = decoded(&joined(cells, &[name.as_bytes(), b"cells.binpb"]))?;
        found.push(subcell(part, library));
    }
    found.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    Ok(found)
}
