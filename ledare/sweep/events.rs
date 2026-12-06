// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a build's event file says of a sweep of Bazel targets: the reader
//! of `ledare_sweep`'s `<name>_table` (sweep_table.rs).
//!
//! A sweep's suite expands into one top-level target of each report, its
//! entry, which Bazel analyses and builds apart, and the event file
//! (`bazel build --build_event_json_file=<file>`) names each one's own root
//! causes. The sweep's manifest lists its own targets by label, each entry
//! with its variant and its check, and each variant's own targets: `read`
//! takes those labels and no other, so that another sweep's entries in the
//! same event file are none of its, whatever their names. Of each entry,
//! its report where it built, and where it didn't, its own root causes: the
//! targets whose analysis failed it, or the failed actions that it waited
//! on, its report's own or a target's that names no variant, as a solver
//! stage that two variants' pools share, each by its event's kind, label
//! and configuration. A cause goes to the report of each entry that names
//! it, and to nothing else, but the failure of one of a variant's own
//! targets, its analysis or its action, where no entry of the variant
//! built: that is the variant's error, once, as it kept every report of
//! the variant from building (proposals/done/bazel_sweeps.md, "The table"). An
//! entry that Bazel stopped for another reason than a failure of analysis,
//! as `SKIPPED`, says so, and an entry that built but whose report the
//! event file names where the reader can't read it, as a remote cache's
//! `bytestream://`, is that report's failure, so that no report is missing
//! without a word.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use python_format::splitlines;
use serde_json::{Map, Value};
use sweep_rust_proto::ledare::SweepManifest;

use crate::record::{Loaded, Own, is_signoff};
use crate::render::{Error, strip};

/// A cause of an entry's failure, each by the event that names it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cause {
    /// A target whose analysis failed it, by its id's kind,
    /// `configuredLabel` or, of a target that failed to load,
    /// `unconfiguredLabel`, its label and its configuration's id.
    Analysis(String, String, String),
    /// Its analysis, where no event names the target that failed it, or
    /// what else stopped it: Bazel's reason and its words.
    Aborted(String, String),
    /// A failed action that it waited on: its label, its primary output and
    /// its configuration's id.
    Action(String, String, String),
    /// Its build's own failure, which names no action: its label and words.
    Target(String, String),
    /// A report that it built that the reader can't read: its label and
    /// why.
    Unread(String, String),
}

/// The reasons of an abort that are a failure of analysis, whose children
/// name the targets that failed it.
const ANALYSIS: [&str; 2] = ["ANALYSIS_FAILURE", "LOADING_FAILURE"];

/// The checks of a sweep's entries that are no report of a variant: its
/// merged parameters, whose digest its record holds
/// (`VariantReport.parameters_sha256`), and the sweep's own estimates and
/// its PDK's entry, of no variant. A variant of which only these built, or
/// its keys' status entries (`SweepKey`), which say a key's status and no
/// result, built no report, as the rule of a variant that failed whole
/// counts them.
pub const NOT_REPORTS: [&str; 3] = [PARAMETERS, "estimates", PDK];

/// The check of a variant's entry of its merged parameters on the process,
/// whose file's digest its record holds.
pub const PARAMETERS: &str = "parameters";

/// The check of the sweep's entry of its PDK (`SweepPdk`), of no variant.
pub const PDK: &str = "pdk";

/// The status of a key's entry whose run answers the key, whose report the
/// entry builds; every other is a status, no report.
pub const RUN: &str = "run";

/// What a remote build of a sweep needs, so that the event file names its
/// reports by their local paths, which it downloads (docs/sweeps.md).
const REMOTE: &str = "build with --nobuild_event_json_file_path_conversion, and with the \
                      reports downloaded, as --remote_download_outputs=toplevel does";

/// The lines that Bazel's console writes of its own, which end a failed
/// action's words in its progress.
const BAZEL_LINES: [&str; 15] = [
    "[",
    "INFO:",
    "ERROR:",
    "WARNING:",
    "DEBUG:",
    "FAILED:",
    "Analyzing:",
    "Loading:",
    "Computing",
    "Fetching",
    "Target ",
    "Aspect ",
    "Use --",
    "Build ",
    "Elapsed time",
];

/// Bazel's hint, after a sandboxed action's failure and before what the
/// action printed, of how to keep its sandbox.
const SANDBOX_HINT: &str = "Use --sandbox_debug";

/// `label` as the event file writes one of the main repository's: without
/// the `@@` that `str` of a Label of it starts with.
pub fn canonical(label: &str) -> String {
    match label.strip_prefix("@@//") {
        Some(rest) => format!("//{rest}"),
        None => label.to_owned(),
    }
}

/// What an event file says of a sweep's entries: each report of each entry
/// that built, its variant, its check, its path and what the build's events
/// record of it (`Loaded`), which the reader held its bytes to and holds them
/// to again when the record parses them (`reports`); each entry's own file,
/// of a key's entry (`SweepKey`) or of the PDK's (`SweepPdk`), which it names
/// after itself, `<name>.txtpb`, parsed of the bytes that the reader read of
/// it once and held to the build's digest of it (`entries`); each entry's
/// failure that is its own report's, its words, by variant and check; each
/// variant's entry's diagnostic of its own file, by variant and check; and
/// each variant's own failure, its words, by variant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    pub reports: Vec<(String, String, Loaded)>,
    pub entries: Vec<(String, String, Own)>,
    pub failures: BTreeMap<(String, String), String>,
    pub causes: BTreeMap<(String, String), Vec<Said>>,
    pub diagnostics: BTreeMap<(String, String), String>,
    pub errors: BTreeMap<String, String>,
}

/// One cause of an entry's failure, as `failures` joins them: its words, and
/// of a failed action, its owner's label and its primary output's path, by
/// which the reader tells the run of an entry of several that wrote it
/// (`record::by_field`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub action: Option<(String, String)>,
    pub words: String,
}

/// The name of an entry's own file, `<name>.txtpb`, of its label.
fn own_name(label: &str) -> String {
    let name = label.rsplit_once(':').map_or(label, |(_, name)| name);
    format!("{name}.txtpb")
}

/// A map that keeps its keys in the order that first named them, as
/// Python's dicts do.
struct Ordered<K, V> {
    entries: Vec<(K, V)>,
}

impl<K: PartialEq + Clone, V> Ordered<K, V> {
    fn new() -> Self {
        Ordered {
            entries: Vec::new(),
        }
    }

    fn get(&self, key: &K) -> Option<&V> {
        self.entries
            .iter()
            .find(|(found, _)| found == key)
            .map(|(_, value)| value)
    }

    fn contains(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    fn setdefault(&mut self, key: &K, value: impl FnOnce() -> V) -> &mut V {
        let at = match self.entries.iter().position(|(found, _)| found == key) {
            Some(at) => at,
            None => {
                self.entries.push((key.clone(), value()));
                self.entries.len() - 1
            }
        };
        &mut self.entries[at].1
    }

    fn put(&mut self, key: &K, value: V) {
        match self.entries.iter().position(|(found, _)| found == key) {
            Some(at) => self.entries[at].1 = value,
            None => self.entries.push((key.clone(), value)),
        }
    }
}

/// A JSON object's member `name`, as Python's `dict.get(name, {})` gives
/// it, an empty object where it has none.
fn object<'a>(value: &'a Value, name: &str) -> &'a Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    value.get(name).and_then(Value::as_object).unwrap_or(&EMPTY)
}

/// A JSON object's string member `name`, "" where it has none.
fn string(value: &Map<String, Value>, name: &str) -> String {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn list<'a>(value: &'a Map<String, Value>, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The configuration id of an event's id or of a child's, "" for none.
fn configuration(found: &Map<String, Value>) -> String {
    found
        .get("configuration")
        .and_then(Value::as_object)
        .map(|configuration| string(configuration, "id"))
        .unwrap_or_default()
}

/// The text of `bytes`, as Python's `read_text(errors="replace")` reads a
/// file: UTF-8, each line's end `\n`.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// Percent-decoded `text`, as Python's `unquote` decodes it.
fn unquote(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).ok();
            if let Some(value) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(value);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The local file of a `file://` URI, as Python's `urlparse` and
/// `unquote` give its path, or None for another: after its network
/// location, up to a query or a fragment, its percent-escapes decoded. A
/// `;` stays the path's, as `urlparse` splits no parameters off a `file`
/// URI's path, and Bazel escapes none in a report's name.
fn local(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // The network location, up to the path, a query or a fragment.
    let start = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let rest = &rest[start..];
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    Some(PathBuf::from(unquote(&rest[..end])))
}

/// A failed action's words: what it wrote to its stderr, else as its
/// console printed it, after the failure's own message, past Bazel's hint of
/// `--sandbox_debug` and up to Bazel's next line of its own, where one place
/// that the console prints the message has words after it; else that
/// message's first line. Bazel prints the message again of an action that a
/// failed one's outputs feed, as the solver's template expansion of a
/// stage's failed compile, with none after it; and of two configurations of
/// one action, each with its own, of which neither is the other's. A place
/// is one of Bazel's own failure lines, which begins `ERROR:`, so that the
/// message within another action's words, which its block prints, gives
/// none of that action's lines.
fn words(action: &Map<String, Value>, console: &str) -> String {
    let message = action
        .get("failureDetail")
        .and_then(Value::as_object)
        .map(|detail| string(detail, "message"))
        .unwrap_or_default();
    let stderr = action
        .get("stderr")
        .and_then(Value::as_object)
        .map(|stderr| string(stderr, "uri"))
        .unwrap_or_default();
    if let Some(path) = local(&stderr)
        && path.exists()
        && let Ok(bytes) = std::fs::read(&path)
    {
        let said = text_of(&bytes);
        let said = strip(&said);
        if !said.is_empty() {
            return said.to_owned();
        }
    }
    if !message.is_empty() {
        let mut found: Vec<String> = Vec::new();
        for (at, _) in console.match_indices(message.as_str()) {
            let line = console[..at].rfind('\n').map_or(0, |end| end + 1);
            if !console[line..at].starts_with("ERROR:") {
                continue;
            }
            let mut said = Vec::new();
            for line in splitlines(&console[at + message.len()..])
                .into_iter()
                .skip(1)
            {
                if line.starts_with(SANDBOX_HINT) {
                    continue;
                }
                if BAZEL_LINES.iter().any(|own| line.starts_with(own)) {
                    break;
                }
                said.push(line);
            }
            let joined = said.join("\n");
            let text = strip(&joined);
            if !text.is_empty() && !found.iter().any(|known| known == text) {
                found.push(text.to_owned());
            }
        }
        if let [text] = found.as_slice() {
            return text.clone();
        }
    }
    splitlines(&message)
        .first()
        .copied()
        .unwrap_or("")
        .to_owned()
}

/// The files of the named sets `ids` and of those that they name.
fn files<'a>(sets: &'a HashMap<String, Value>, ids: &[String]) -> Vec<&'a Map<String, Value>> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut pending: std::collections::VecDeque<String> = ids.iter().cloned().collect();
    while let Some(named) = pending.pop_front() {
        if !seen.insert(named.clone()) {
            continue;
        }
        let Some(files) = sets.get(&named).and_then(Value::as_object) else {
            continue;
        };
        found.extend(list(files, "files").iter().filter_map(Value::as_object));
        pending.extend(
            list(files, "fileSets")
                .iter()
                .filter_map(Value::as_object)
                .map(|nested| string(nested, "id")),
        );
    }
    found
}

/// A file that the reader can't take, by its name in the event file, or ""
/// where none is named, and why.
type Unread = (String, String);

/// What the build's events record of a file that they name of an entry: its
/// name there, its length, where they record one, and its digest, by the
/// build's digest function, which the bytes that the reader reads of it must
/// match, each time that it reads them (`Recorded::judge`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    name: String,
    length: Option<u64>,
    digest: String,
    function: DigestFunction,
}

impl Recorded {
    /// Whether the file at `path`, of `length` bytes, whose digest by the
    /// build's digest function is `found`, where the reader computed one, is
    /// the one that the build wrote, or why not. A file whose bytes aren't
    /// those that the events record of it, its `length` and its `digest`,
    /// isn't the one that the build wrote, as a later build may have replaced
    /// it at its path. Bazel writes `digest` by the build's digest function
    /// (`DigestFunction`): of one that the reader computes, SHA-256, SHA-384
    /// or SHA-512, the digest and the length are compared; a file of no
    /// digest, or of another function, as BLAKE3, whose digest no crate of
    /// the reader's computes, can't be verified, which is its failure, never a
    /// file taken by its length alone.
    pub fn judge(&self, path: &Path, length: u64, found: Option<&str>) -> Result<(), String> {
        let name = &self.name;
        let mut differs = Vec::new();
        if let Some(recorded) = self.length
            && recorded != length
        {
            differs.push(format!("{length} bytes, not the build's {recorded}"));
        }
        if let Some(found) = found
            && found != self.digest
        {
            differs.push(format!(
                "its {} {found}, not the build's digest {}",
                self.function.name(),
                self.digest
            ));
        }
        if !differs.is_empty() {
            return Err(format!(
                "its file {name} at {} isn't the one that the build wrote: {}; a later build may \
                 have replaced it: build the sweep again",
                path.display(),
                differs.join(", ")
            ));
        }
        if self.digest.is_empty() {
            return Err(format!(
                "its file {name} at {} can't be verified: the event file records no digest of it",
                path.display()
            ));
        }
        if found.is_none() {
            return Err(format!(
                "its file {name} at {} can't be verified: the build's digest function, {}, is \
                 none that the reader computes (SHA-256, SHA-384, SHA-512): build the sweep with \
                 --digest_function=sha256",
                path.display(),
                self.function.name()
            ));
        }
        Ok(())
    }

    /// The digest of `bytes` by the build's digest function, where the
    /// events record one and the reader computes it.
    pub fn digest_of(&self, bytes: &[u8]) -> Option<String> {
        if self.digest.is_empty() {
            return None;
        }
        self.function.digest(bytes)
    }

    /// Why a file at `path` that the reader can't read can't be read.
    pub fn unread(&self, path: &Path, error: &str) -> String {
        format!(
            "its file {} at {} can't be read: {error}",
            self.name,
            path.display()
        )
    }
}

/// Of each file whose digest the reader computed, by its path, its length
/// and its digest by the build's digest function, or why it can't be read:
/// each file read once, in pieces, its bytes kept by no one, though several
/// entries name it, as each entry of a run's keys names its report.
type Hashed = HashMap<PathBuf, Result<(u64, String), String>>;

/// The files that the named sets `ids`, an entry's default outputs, name,
/// each with what the events record of it (`Loaded`), not yet held to it;
/// and why each other can't be read, as a remote build's.
fn listed_files(
    sets: &HashMap<String, Value>,
    ids: &[String],
    function: &DigestFunction,
) -> (Vec<Loaded>, Vec<Unread>) {
    let (found, unread) = located_reports(sets, ids);
    let listed = found
        .into_iter()
        .map(|(path, file)| Loaded {
            path,
            recorded: Some(Recorded {
                name: string(file, "name"),
                length: match file.get("length") {
                    Some(Value::String(length)) => length.parse::<u64>().ok(),
                    Some(Value::Number(length)) => length.as_u64(),
                    _ => None,
                },
                digest: string(file, "digest"),
                function: function.clone(),
            }),
        })
        .collect();
    (listed, unread)
}

/// Whether `file`, a report that the events name of an entry, is the one
/// that the build wrote, or why not (`Recorded::judge`): its bytes read in
/// pieces and hashed, each file once (`hashed`), and kept by no one, as the
/// record reads them again when it parses them and holds them to the same
/// digest (`record::Loaded::bytes`). Each file that the events name of an
/// entry is held to what they record of it, of every entry, its reports and
/// its own file alike, whatever else they name of it, so that no file that
/// another build put at its path is placed as this one's.
fn verified(file: &Loaded, hashed: &mut Hashed) -> Result<(), String> {
    let Some(recorded) = &file.recorded else {
        return Ok(());
    };
    let path = &file.path;
    if recorded.digest.is_empty() || matches!(recorded.function, DigestFunction::Other(_)) {
        let length = std::fs::metadata(path)
            .map_err(|error| recorded.unread(path, &error.to_string()))?
            .len();
        return recorded.judge(path, length, None);
    }
    let (length, found) = hashed
        .entry(path.clone())
        .or_insert_with(|| {
            recorded
                .function
                .of_file(path)
                .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(|error| recorded.unread(path, &error))?;
    recorded.judge(path, length, Some(&found))
}

/// A build's digest function, its startup option `--digest_function`, as
/// Bazel takes its value, in any case, by which it writes each file's
/// `digest`: none, Bazel's default, is SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DigestFunction {
    Sha256,
    Sha384,
    Sha512,
    /// One that no crate of the reader's computes, as BLAKE3, by its name.
    Other(String),
}

impl DigestFunction {
    fn of(function: &str) -> DigestFunction {
        let name: String = function
            .chars()
            .filter(|c| *c != '-' && *c != '_')
            .collect::<String>()
            .to_ascii_lowercase();
        match name.as_str() {
            "" | "sha256" => DigestFunction::Sha256,
            "sha384" => DigestFunction::Sha384,
            "sha512" => DigestFunction::Sha512,
            _ => DigestFunction::Other(function.to_owned()),
        }
    }

    fn name(&self) -> &str {
        match self {
            DigestFunction::Sha256 => "sha256",
            DigestFunction::Sha384 => "sha384",
            DigestFunction::Sha512 => "sha512",
            DigestFunction::Other(name) => name,
        }
    }

    /// The digest of `bytes`, in lowercase hex, as Bazel writes it, or None
    /// of a function that the reader doesn't compute.
    fn digest(&self, bytes: &[u8]) -> Option<String> {
        use sha2::Digest;
        match self {
            DigestFunction::Sha256 => Some(hex(&sha2::Sha256::digest(bytes))),
            DigestFunction::Sha384 => Some(hex(&sha2::Sha384::digest(bytes))),
            DigestFunction::Sha512 => Some(hex(&sha2::Sha512::digest(bytes))),
            DigestFunction::Other(_) => None,
        }
    }

    /// The length of the file at `path` and its digest, as `digest` gives
    /// it, of its bytes read in pieces, none of them kept; of a function that
    /// the reader doesn't compute, its length and no digest.
    fn of_file(&self, path: &Path) -> std::io::Result<(u64, String)> {
        match self {
            DigestFunction::Sha256 => streamed::<sha2::Sha256>(path),
            DigestFunction::Sha384 => streamed::<sha2::Sha384>(path),
            DigestFunction::Sha512 => streamed::<sha2::Sha512>(path),
            DigestFunction::Other(_) => Ok((std::fs::metadata(path)?.len(), String::new())),
        }
    }
}

/// `digest` in lowercase hex, as Bazel writes it.
fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The length of the file at `path` and its digest by `D`, of its bytes
/// read in pieces of 64 KiB, none of them kept.
fn streamed<D: sha2::Digest>(path: &Path) -> std::io::Result<(u64, String)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = D::new();
    let mut piece = vec![0_u8; 1 << 16];
    let mut length = 0_u64;
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            break;
        }
        hasher.update(&piece[..read]);
        length += read as u64;
    }
    Ok((length, hex(&hasher.finalize())))
}

/// A report's local path with what the event file says of its file.
type Located<'a> = (PathBuf, &'a Map<String, Value>);

/// The reports among the files of the named sets `ids`, an entry's
/// default outputs, each that the reader can read by its local path, with
/// its file's event, and why each other can't be.
fn located_reports<'a>(
    sets: &'a HashMap<String, Value>,
    ids: &[String],
) -> (Vec<Located<'a>>, Vec<Unread>) {
    let mut readable = Vec::new();
    let mut unread = Vec::new();
    for file in files(sets, ids) {
        let name = string(file, "name");
        if !name.ends_with(".binpb") && !name.ends_with(".txtpb") {
            continue;
        }
        let uri = string(file, "uri");
        match local(&uri) {
            None => unread.push((
                name.clone(),
                format!("the event file names its report {name} at {uri}: {REMOTE}"),
            )),
            Some(path) if !path.exists() => unread.push((
                name.clone(),
                format!(
                    "its report {name} is no longer at {}, which a later build or a clean may \
                     have removed: build the sweep again",
                    path.display()
                ),
            )),
            Some(path) => readable.push((path, file)),
        }
    }
    if readable.is_empty() && unread.is_empty() {
        unread.push((
            String::new(),
            "the event file names no report of it".to_owned(),
        ));
    }
    (readable, unread)
}

/// Bazel's console escapes that colour its words, removed.
fn uncoloured(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    let bytes = text.as_bytes();
    while let Some((at, c)) = chars.next() {
        if c == '\x1b' && bytes.get(at + 1) == Some(&b'[') {
            let mut end = at + 2;
            while bytes
                .get(end)
                .is_some_and(|b| b.is_ascii_digit() || *b == b';')
            {
                end += 1;
            }
            if bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
                while chars.peek().is_some_and(|(next, _)| *next <= end) {
                    chars.next();
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// What the build event file at `path` (JSON, one event a line) says of
/// the sweep whose manifest is `manifest`: the reports that its entries
/// built, and each failure, its entry's report's or its variant's.
pub fn read(path: &Path, manifest: &SweepManifest) -> Result<Read, Error> {
    let bytes =
        std::fs::read(path).map_err(|error| Error(format!("{}: {error}", path.display())))?;
    let text =
        String::from_utf8(bytes).map_err(|_| Error(format!("{}: not UTF-8", path.display())))?;
    let mut entries: HashMap<String, (String, String)> = HashMap::new();
    // Each entry's label by its variant and check, the manifest's last of
    // one, as Python's dicts of them keep it.
    let mut labels: HashMap<(String, String), String> = HashMap::new();
    for entry in &manifest.entries {
        let place = (entry.variant.clone(), entry.check.clone());
        entries.insert(canonical(&entry.label), place.clone());
        labels.insert(place, canonical(&entry.label));
    }
    let mut own: HashMap<String, String> = HashMap::new();
    for found in &manifest.own {
        own.insert(canonical(&found.label), found.variant.clone());
    }
    let mut sets: HashMap<String, Value> = HashMap::new();
    let mut built: Ordered<(String, String), Vec<String>> = Ordered::new();
    // Of each entry whose build failed, the named sets of its default
    // outputs that built, which Bazel names in an incomplete output group: a
    // run's report that built beside one that failed, and the entry's own
    // file.
    let mut partial: Ordered<(String, String), Vec<String>> = Ordered::new();
    let mut causes: Ordered<(String, String), Vec<Cause>> = Ordered::new();
    // Each aborted target's words, by its event's kind, label and
    // configuration id, so that two configurations of one label keep their
    // own.
    let mut aborted: HashMap<(String, String, String), String> = HashMap::new();
    let mut actions: HashMap<(String, String, String), Map<String, Value>> = HashMap::new();
    // Of each entry that Bazel stopped, by its reason, its words, where no
    // event names a target that failed it.
    let mut stopped: Ordered<(String, String), (String, String)> = Ordered::new();
    let mut console = String::new();
    // The build's digest function, by which Bazel writes each file's
    // `digest`: its startup option `--digest_function`, which the options'
    // event names, or none, Bazel's default, SHA-256.
    let mut digest_function = String::new();
    for line in splitlines(&text) {
        if strip(line).is_empty() {
            continue;
        }
        let event: Value = serde_json::from_str(line)
            .map_err(|error| Error(format!("{}: {error}", path.display())))?;
        if let Some(said) = object(&event, "progress")
            .get("stderr")
            .and_then(Value::as_str)
        {
            console.push_str(said);
        }
        let key = object(&event, "id");
        let kind = key.keys().next().cloned().unwrap_or_default();
        let found = match key.get(&kind) {
            None => Map::new(),
            Some(found) => match found.as_object() {
                Some(found) => found.clone(),
                None => continue,
            },
        };
        let label = canonical(&string(&found, "label"));
        match kind.as_str() {
            "optionsParsed" => {
                let options = object(&event, "optionsParsed");
                for field in ["startupOptions", "explicitStartupOptions"] {
                    for option in list(options, field).iter().filter_map(Value::as_str) {
                        if let Some(value) = option.strip_prefix("--digest_function=") {
                            value.clone_into(&mut digest_function);
                        }
                    }
                }
            }
            "namedSet" => {
                sets.insert(
                    string(&found, "id"),
                    event
                        .get("namedSetOfFiles")
                        .cloned()
                        .unwrap_or(Value::Object(Map::new())),
                );
            }
            "actionCompleted" => {
                actions.insert(
                    (
                        label.clone(),
                        string(&found, "primaryOutput"),
                        configuration(&found),
                    ),
                    object(&event, "action").clone(),
                );
            }
            "configuredLabel" | "unconfiguredLabel" if event.get("aborted").is_some() => {
                aborted.insert(
                    (kind.clone(), label.clone(), configuration(&found)),
                    string(object(&event, "aborted"), "description"),
                );
            }
            _ => {}
        }

        // The sweep's own entries alone, by their exact labels, whatever
        // their configuration; not an aspect's events of them.
        if !matches!(kind.as_str(), "targetConfigured" | "targetCompleted")
            || found.contains_key("aspect")
        {
            continue;
        }
        let Some(place) = entries.get(&label) else {
            continue;
        };
        causes.setdefault(place, Vec::new);
        if event.get("aborted").is_some() {
            let abort = object(&event, "aborted");
            let reason = string(abort, "reason");
            let description = string(abort, "description");
            if !ANALYSIS.contains(&reason.as_str()) {
                // Not a failure: Bazel's reason stays the entry's status,
                // which a report that built overrides.
                stopped.put(place, (reason, description));
                continue;
            }
            // Its analysis failed: the targets that failed it are its
            // children. Bazel may send an entry's abort twice, once without
            // them: the placeholder goes where no event names one.
            let named = causes.setdefault(place, Vec::new);
            for child in event
                .get("children")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice)
            {
                for which in ["configuredLabel", "unconfiguredLabel"] {
                    if let Some(target) = child.get(which).and_then(Value::as_object) {
                        let cause = Cause::Analysis(
                            which.to_owned(),
                            canonical(&string(target, "label")),
                            configuration(target),
                        );
                        if !named.contains(&cause) {
                            named.push(cause);
                        }
                    }
                }
            }
            if !named
                .iter()
                .any(|cause| matches!(cause, Cause::Analysis(..)))
            {
                stopped.put(place, (reason, description));
            }
        } else if kind == "targetCompleted" {
            let completed = object(&event, "completed");
            if completed.get("success").is_some_and(truthy) {
                // Built, if with no default outputs, so that its report's
                // absence is named rather than lost.
                let ids = built.setdefault(place, Vec::new);
                for group in list(completed, "outputGroup")
                    .iter()
                    .filter_map(Value::as_object)
                {
                    if group.get("name").and_then(Value::as_str) == Some("default") {
                        ids.extend(
                            list(group, "fileSets")
                                .iter()
                                .filter_map(Value::as_object)
                                .map(|fileset| string(fileset, "id")),
                        );
                    }
                }
                continue;
            }
            // Its build failed: what of its default outputs built, and the
            // failed actions that it waited on, its root causes, its
            // children.
            let ids = partial.setdefault(place, Vec::new);
            for group in list(completed, "outputGroup")
                .iter()
                .filter_map(Value::as_object)
            {
                if group.get("name").and_then(Value::as_str) == Some("default") {
                    ids.extend(
                        list(group, "fileSets")
                            .iter()
                            .filter_map(Value::as_object)
                            .map(|fileset| string(fileset, "id")),
                    );
                }
            }
            let named = causes.setdefault(place, Vec::new);
            let before = named.len();
            for child in event
                .get("children")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice)
            {
                if let Some(action) = child.get("actionCompleted").and_then(Value::as_object) {
                    let cause = Cause::Action(
                        canonical(&string(action, "label")),
                        string(action, "primaryOutput"),
                        configuration(action),
                    );
                    if !named.contains(&cause) {
                        named.push(cause);
                    }
                }
            }
            if named.len() == before {
                let detail = completed
                    .get("failureDetail")
                    .and_then(Value::as_object)
                    .map(|detail| string(detail, "message"))
                    .unwrap_or_default();
                named.push(Cause::Target(
                    label.clone(),
                    if detail.is_empty() {
                        "its build failed".to_owned()
                    } else {
                        detail
                    },
                ));
            }
        }
    }

    // What built: each report that the build wrote, held to the build's
    // digest of it, its bytes kept by no one, as the record reads them again
    // when it parses them and holds them to the same digest; and each entry's
    // own file, which it names after itself, of a key's entry, whose status a
    // key that no run answers is, and of the PDK's, parsed of the bytes that
    // the reader read of it once and held to the build's digest of it; and of
    // an entry whose report or file can't be read, why, as its failure, which
    // no report it built overrides. Of an entry of a variant's sign-off
    // (`record::is_signoff`, as the manifest names it), its own file, its
    // file of its runs, that can't be read, isn't the build's, or that the
    // event file doesn't name, is a diagnostic of the entry's, never its
    // failure: its reports stand, as the PDK's entry names their runs
    // (`record::by_field`).
    let mut reports = Vec::new();
    let mut owned = Vec::new();
    let mut statuses: HashSet<(String, String)> = HashSet::new();
    let mut diagnostics: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let function = DigestFunction::of(&digest_function);
    let mut hashed = Hashed::new();
    let is_own =
        |name: &Path, own: &str| name.file_name().and_then(|name| name.to_str()) == Some(own);
    let unnamed = |own: &str| format!("the event file names no file {own} of it");
    for (place, ids) in &built.entries {
        let own = own_name(&labels[place]);
        let signoff = is_signoff(&place.0, &place.1);
        let (listed, unread) = listed_files(&sets, ids, &function);
        let mut named_own = false;
        let mut failed = Vec::new();
        for (name, words) in unread {
            if is_own(Path::new(&name), &own) {
                named_own = true;
                if signoff {
                    diagnostics.entry(place.clone()).or_default().push(words);
                    continue;
                }
            }
            failed.push(words);
        }
        for file in listed {
            if !is_own(&file.path, &own) {
                match verified(&file, &mut hashed) {
                    Ok(()) => reports.push((place.0.clone(), place.1.clone(), file)),
                    Err(words) => failed.push(words),
                }
                continue;
            }
            named_own = true;
            match Own::read(&place.0, &place.1, &file) {
                Ok(found) => {
                    if signoff && matches!(&found, Own::Key(key) if key.runs.is_empty()) {
                        statuses.insert(place.clone());
                    }
                    owned.push((place.0.clone(), place.1.clone(), found));
                }
                Err(Error(words)) if signoff => {
                    diagnostics.entry(place.clone()).or_default().push(words);
                }
                Err(Error(words)) => failed.push(words),
            }
        }
        if signoff && !named_own {
            diagnostics
                .entry(place.clone())
                .or_default()
                .push(unnamed(&own));
        }
        causes.put(
            place,
            failed
                .into_iter()
                .map(|words| Cause::Unread(labels[place].clone(), words))
                .collect(),
        );
    }
    // What built of an entry of a variant's sign-off that failed, as the
    // manifest names it, whatever else the event file names of it: each
    // report that the build wrote, as a run's that built beside a run that
    // failed, and its own file, which names its runs, where the event file
    // names it, else a diagnostic, its reports placed by the PDK's entry's
    // names of their runs; and why a report that its build names can't be
    // read, as a later build replaced it, beside its failure, and its own
    // file's, a diagnostic. Of an entry of another kind, as a spec check's of
    // shards, nothing, so that it shows its failure alone, as before the
    // entries were a key's.
    let mut partly_built: HashSet<(String, String)> = HashSet::new();
    for (place, ids) in &partial.entries {
        if ids.is_empty() || built.contains(place) || !is_signoff(&place.0, &place.1) {
            continue;
        }
        let own = own_name(&labels[place]);
        let (listed, unread) = listed_files(&sets, ids, &function);
        let mut named_own = false;
        let mut refused = Vec::new();
        for file in listed {
            if !is_own(&file.path, &own) {
                match verified(&file, &mut hashed) {
                    Ok(()) => {
                        reports.push((place.0.clone(), place.1.clone(), file));
                        partly_built.insert(place.clone());
                    }
                    Err(words) => refused.push(words),
                }
                continue;
            }
            named_own = true;
            match Own::read(&place.0, &place.1, &file) {
                Ok(found) => owned.push((place.0.clone(), place.1.clone(), found)),
                Err(Error(words)) => diagnostics.entry(place.clone()).or_default().push(words),
            }
        }
        let named = causes.setdefault(place, Vec::new);
        for (name, words) in unread {
            if is_own(Path::new(&name), &own) {
                named_own = true;
                diagnostics.entry(place.clone()).or_default().push(words);
                continue;
            }
            refused.push(words);
        }
        for words in refused {
            let cause = Cause::Unread(labels[place].clone(), words);
            if !named.contains(&cause) {
                named.push(cause);
            }
        }
        if !named_own {
            diagnostics
                .entry(place.clone())
                .or_default()
                .push(unnamed(&own));
        }
    }
    for (place, (reason, description)) in &stopped.entries {
        let analysed = causes.get(place).is_some_and(|named| {
            named
                .iter()
                .any(|cause| matches!(cause, Cause::Analysis(..)))
        });
        if !built.contains(place) && !analysed {
            causes
                .setdefault(place, Vec::new)
                .push(Cause::Aborted(reason.clone(), description.clone()));
        }
    }
    let printed = uncoloured(&console);
    let said = |cause: &Cause| -> String {
        match cause {
            Cause::Analysis(which, label, configuration) => {
                let description = aborted
                    .get(&(which.clone(), label.clone(), configuration.clone()))
                    .map_or("", String::as_str);
                format!(
                    "the analysis of {label} failed: {}",
                    splitlines(strip(description)).last().copied().unwrap_or("")
                )
            }
            Cause::Aborted(reason, description) => {
                let lines = splitlines(strip(description));
                if ANALYSIS.contains(&reason.as_str()) {
                    return format!(
                        "the analysis of its target failed: {}",
                        lines.last().copied().unwrap_or("")
                    );
                }
                format!(
                    "Bazel stopped it ({})",
                    if reason.is_empty() {
                        "no reason"
                    } else {
                        reason
                    }
                ) + &lines
                    .last()
                    .map(|last| format!(": {last}"))
                    .unwrap_or_default()
            }
            Cause::Unread(label, words) => {
                format!("{label} built, but the reader can't read it: {words}")
            }
            Cause::Target(label, words) => format!("{label} failed: {words}"),
            Cause::Action(label, output, configuration) => {
                let empty = Map::new();
                let action = actions
                    .get(&(label.clone(), output.clone(), configuration.clone()))
                    .unwrap_or(&empty);
                let mnemonic = string(action, "type");
                format!(
                    "{label}'s {} failed:\n{}",
                    if mnemonic.is_empty() {
                        "action"
                    } else {
                        &mnemonic
                    },
                    words(action, &printed)
                )
            }
        }
    };

    // A variant of which no report built, whose own target failed, failed
    // whole: that is its error, once. Where a report of it built, the
    // failure of its own target is each report's that it kept from
    // building, as a failed merge of its requirements keeps its layout's
    // checks. An entry that is no report (`NOT_REPORTS`), as its merged
    // parameters', which build before most of its own targets can fail,
    // isn't one, nor is a key's status entry, which says the key's status
    // alone.
    let built_variants: HashSet<&String> = built
        .entries
        .iter()
        .map(|(place, _)| place)
        .filter(|place| !NOT_REPORTS.contains(&place.1.as_str()) && !statuses.contains(place))
        .chain(
            partly_built
                .iter()
                .filter(|place| !NOT_REPORTS.contains(&place.1.as_str())),
        )
        .map(|(variant, _)| variant)
        .collect();
    let whole: HashSet<&String> = causes
        .entries
        .iter()
        .map(|((variant, _), _)| variant)
        .filter(|variant| !built_variants.contains(variant))
        .collect();
    let mut failures = BTreeMap::new();
    let mut each = BTreeMap::new();
    let mut errors: Ordered<String, Vec<String>> = Ordered::new();
    for ((variant, check), named) in &causes.entries {
        let mut mine = Vec::new();
        let mut told: Vec<Said> = Vec::new();
        for cause in named {
            let owner = match cause {
                Cause::Analysis(_, label, _) | Cause::Action(label, _, _) => own.get(label),
                _ => None,
            };
            if owner == Some(variant) && whole.contains(variant) {
                let words = said(cause);
                let found = errors.setdefault(variant, Vec::new);
                if !found.contains(&words) {
                    found.push(words);
                }
            } else {
                let words = said(cause);
                told.push(Said {
                    action: match cause {
                        Cause::Action(label, output, _) => Some((label.clone(), output.clone())),
                        _ => None,
                    },
                    words: words.clone(),
                });
                mine.push(words);
            }
        }
        if !mine.is_empty() {
            failures.insert((variant.clone(), check.clone()), mine.join("\n"));
            each.insert((variant.clone(), check.clone()), told);
        }
    }
    Ok(Read {
        reports,
        entries: owned,
        failures,
        causes: each,
        diagnostics: diagnostics
            .into_iter()
            .map(|(place, words)| {
                let said = format!(
                    "the reader can't read {}'s file of its runs: {}",
                    labels[&place],
                    words.join("\n")
                );
                (place, said)
            })
            .collect(),
        errors: errors
            .entries
            .into_iter()
            .map(|(variant, words)| (variant, words.join("\n")))
            .collect(),
    })
}

/// Whether a JSON value is true as Python's truth tests it.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(found) => *found,
        Value::Number(number) => number.as_f64().is_some_and(|found| found != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(members) => !members.is_empty(),
    }
}
