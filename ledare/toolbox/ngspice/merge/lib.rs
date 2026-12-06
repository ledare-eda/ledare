// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Merges a stage's plan and makes its solver sessions.
//!
//! A sky130A session is almost all loading the models, about 1 s of CPU,
//! where an operating point takes milliseconds. So the requests of a stage
//! whose decks share every line but those that set their testbenches' own
//! sources' DC values and run their analyses (a corner's supplies, a
//! test's DC inputs at them, or a DAC's codes) simulate in one session
//! (`key`, `sessions`), which `combined_request` writes: their shared
//! lines, then each request's own. A Monte Carlo sample's deck shares its
//! lines again between each two seeds' own (`parts`): the next seed's
//! start, after the seed's read-back on a PDK whose subcircuits take
//! Ledare's estimate of each finger's stress, which reads the circuit again
//! with every dealt value negated, so that every request's analyses of a
//! seed run on one reading of the circuit. Only decks of operating
//! points and AC analyses share any (`shares` in
//! ledare/toolbox/ngspice/compile/deck.rs), and each of them sets its sources
//! so, alone or not: ngspice carries no state from one request's analyses to the
//! next's that moves a result, so a request's results are the same, to the
//! bit, whatever shares its session. The plans name each session of
//! several with its requests (`Preparation.combined`), by which `Results`
//! (ledare/spec/runner/results.rs) reads a request's result from its
//! session's.
//!
//! What this writes is in the key of every solver action, so it writes the
//! bytes that the Python merging that it replaced wrote, to the bit
//! (merge_test.py), but where requests with the models that deal mismatch
//! share a session, which the Python never merged: protobuf's deterministic
//! encoding, which prost's is for these messages (no maps; prost writes a
//! message's fields in the order of their numbers, and packs repeated
//! numbers, as proto3 does; copy_test.py holds it to Python's), and a
//! deck's shared length counted in characters (code points), as Python
//! counted it, not in bytes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use lowered_proto::ledare::toolbox::ngspice::{
    LoweredOutput as Output, LoweredRequest as SessionRequest,
};
use preparation_proto::ledare::spec::{CombinedSession, Preparation};
use prost::Message;
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

/// The placeholder for the directory that a deck writes its outputs to
/// (`kernel.OUTPUT` in ledare/sim/kernel.py).
pub const OUTPUT: &str = "@LEDARE_OUTPUT@";

/// How every deck ends.
const END: &str = ".endc\n.end\n";

/// Why merging failed, which the tool prints.
#[derive(Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn error<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The digest that names `request` (`kernel.digest`): SHA-256 of its
/// deterministic encoding, in lowercase hex.
pub fn digest(request: &SessionRequest) -> String {
    hex(&Sha256::digest(request.encode_to_vec()))
}

/// The byte offset in `text` of its character at `index`, counted in code
/// points, as Python indexes a string; `text.len()` at its length, None past
/// it.
fn offset(text: &str, index: usize) -> Option<usize> {
    if index == 0 {
        return Some(0);
    }
    text.char_indices()
        .nth(index - 1)
        .map(|(at, found)| at + found.len_utf8())
}

/// The byte offsets in `text` of its characters at `indices`, which
/// increase, as `offset` gives each, in one pass over it: a Monte Carlo
/// deck of eight seeds has fifteen seams.
fn offsets(text: &str, indices: &[u32]) -> Vec<Option<usize>> {
    let mut starts = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()));
    let mut position = 0usize;
    let mut current = starts.next();
    indices
        .iter()
        .map(|&index| {
            while position < index as usize && current.is_some() {
                current = starts.next();
                position += 1;
            }
            current.filter(|_| position == index as usize)
        })
        .collect()
}

/// `text[:index]` in Python: its first `index` characters, all of it where
/// it has fewer.
fn prefix(text: &str, index: usize) -> &str {
    &text[..offset(text, index).unwrap_or(text.len())]
}

/// Whether the character of `text` before the one at `index` (which
/// `offset` finds) is the end of a line.
fn ends_line(text: &str, index: usize) -> bool {
    // A character that ends in the byte '\n' is '\n': in UTF-8 no other
    // character has an ASCII byte.
    index > 0 && text.as_bytes()[index - 1] == b'\n'
}

/// What the requests that may share a session with `request` share, whose
/// deck's first `shared` characters are its shared lines
/// (`PreparedSession.shared`), and of a Monte Carlo sample's, its lines
/// between its seeds' own, which `seams` bounds (`PreparedSession.seams`):
/// a digest of those lines and of its `.spiceinit`; None for a request that
/// simulates alone (`shared` 0).
pub fn key(request: &SessionRequest, shared: u32, seams: &[u32]) -> Result<Option<String>, Error> {
    if shared == 0 {
        return Ok(None);
    }
    let deck = &request.deck;
    let mut found = Sha256::new();
    if seams.is_empty() {
        let at = offset(deck, shared as usize);
        match at {
            Some(at) if at < deck.len() && ends_line(deck, at) => {
                found.update(&deck.as_bytes()[..at]);
            }
            _ => return error(format!("a deck can't share its first {shared} characters")),
        }
    } else {
        // Each of its shared parts by its length, apart from a deck's first
        // lines, which start with its title.
        found.update(b"\0seams");
        for part in parts(request, shared, seams)?.shared {
            found.update((part.len() as u64).to_le_bytes());
            found.update(part.as_bytes());
        }
    }
    for line in &request.spiceinit {
        found.update(b"\0");
        found.update(line.as_bytes());
    }
    Ok(Some(hex(&found.finalize())))
}

/// The solver sessions of the requests whose digests `keys` holds, each
/// with its `key`: by their requests, a request alone where no other has
/// its key, or with every request that has it, in the order of their
/// digests; the sessions in the order of their first requests' digests.
pub fn sessions(keys: &BTreeMap<String, Option<String>>) -> Vec<Vec<String>> {
    let mut found: Vec<Vec<String>> = Vec::new();
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    for (digest, key) in keys {
        match key {
            None => found.push(vec![digest.clone()]),
            Some(key) => match by_key.get(key.as_str()) {
                Some(&at) => found[at].push(digest.clone()),
                None => {
                    by_key.insert(key.as_str(), found.len());
                    found.push(vec![digest.clone()]);
                }
            },
        }
    }
    found.sort();
    found
}

/// A deck, cut where its shared lines and its own meet: its shared parts,
/// the first its first lines and the last its end, and between each two,
/// one of its own, which sets its sources and runs its analyses, a Monte
/// Carlo seed's each.
struct Parts<'a> {
    shared: Vec<&'a str>,
    own: Vec<&'a str>,
}

/// `request`'s deck's parts, of a deck whose first `shared` characters it
/// shares and whose own lines then end at `seams`' first, its shared lines
/// again at the next, and so on (`PreparedSession.seams`), each counted in
/// characters; with no `seams`, its own lines are the rest of the deck but
/// its end.
fn parts<'a>(request: &'a SessionRequest, shared: u32, seams: &[u32]) -> Result<Parts<'a>, Error> {
    let deck = &request.deck;
    let length = deck.chars().count() as i64;
    let shared_chars = i64::from(shared);
    if !(0 < shared_chars && shared_chars <= length - END.len() as i64) || !deck.ends_with(END) {
        return error(format!("a deck that shares {shared} characters isn't one"));
    }
    let at = offset(deck, shared as usize).expect("within the deck");
    if !ends_line(deck, at) {
        return error("a deck's shared lines end at the end of a line");
    }
    let end = deck.len() - END.len();
    let mut cuts = vec![at];
    if seams.is_empty() {
        cuts.push(end);
    } else {
        let between = || error(format!("a deck's seams {seams:?} aren't between its lines"));
        if seams
            .iter()
            .zip(std::iter::once(&shared).chain(seams))
            .any(|(seam, last)| seam <= last)
        {
            return between();
        }
        for at in offsets(deck, seams) {
            match at {
                Some(at) if at <= end && ends_line(deck, at) => cuts.push(at),
                _ => return between(),
            }
        }
        if seams.len().is_multiple_of(2) {
            return error(format!("a deck's seams {seams:?} don't end its own lines"));
        }
    }
    cuts.push(deck.len());
    let mut found = Parts {
        shared: vec![&deck[..at]],
        own: Vec::new(),
    };
    for (index, pair) in cuts.windows(2).enumerate() {
        let part = &deck[pair[0]..pair[1]];
        if index % 2 == 0 {
            found.own.push(part);
        } else {
            found.shared.push(part);
        }
    }
    Ok(found)
}

/// The names of the outputs that `lines` write.
fn written(lines: &str) -> Vec<&str> {
    let written_to = format!("{OUTPUT}/");
    lines
        .match_indices(written_to.as_str())
        .map(|(at, _)| {
            let name = &lines[at + written_to.len()..];
            name.split(|c: char| c.is_whitespace()).next().unwrap_or("")
        })
        .collect()
}

/// A member of a session: a request, and the length of its deck's lines
/// that the session's members share and its seams (`parts`).
pub type Member = (SessionRequest, u32, Vec<u32>);

/// One solver session of `members` (the deck compiler's): their shared
/// lines once, and between each two parts of them, each request's own of
/// that part, in their order, which set its sources and run its analyses,
/// the request at position k writing its outputs as "m<k>_<name>"
/// (ledare/spec/runner/results.rs, `member_result`); and the names of the outputs that
/// their shared lines write, once for them all, each under its own name
/// (`CombinedSession.shared_outputs`).
pub fn combined_request(members: &[Member]) -> Result<(SessionRequest, Vec<String>), Error> {
    let (first, length, _) = &members[0];
    let shared = prefix(&first.deck, *length as usize);
    let mut cut: Vec<Parts> = Vec::new();
    for (request, length, seams) in members {
        if prefix(&request.deck, *length as usize) != shared {
            return error("requests of a session share different lines");
        }
        let found = parts(request, *length, seams)?;
        if let Some(earlier) = cut.first()
            && found.shared != earlier.shared
        {
            return error("requests of a session share different lines");
        }
        let total: usize = found
            .shared
            .iter()
            .chain(&found.own)
            .map(|part| written(part).len())
            .sum();
        if total != request.outputs.len() {
            return error(format!(
                "a deck writes {total} outputs where its request names {}",
                request.outputs.len()
            ));
        }
        cut.push(found);
    }
    let common: BTreeSet<&str> = cut[0]
        .shared
        .iter()
        .flat_map(|part| written(part))
        .collect();
    let written_to = format!("{OUTPUT}/");
    let mut outputs: Vec<Output> = Vec::new();
    for (position, (request, _, _)) in members.iter().enumerate() {
        let member = deck_words::member(position);
        outputs.extend(
            request
                .outputs
                .iter()
                .filter(|output| !common.contains(output.name.as_str()))
                .map(|output| Output {
                    name: format!("{member}{}", output.name),
                    plot_prefix: output.plot_prefix.clone(),
                    text: output.text,
                }),
        );
    }
    let (first, _, _) = &members[0];
    let shared_outputs: Vec<String> = first
        .outputs
        .iter()
        .filter(|output| common.contains(output.name.as_str()))
        .map(|output| output.name.clone())
        .collect();
    if shared_outputs.len() != common.len() {
        return error("a deck's shared lines write an output that its request doesn't name");
    }
    outputs.extend(
        first
            .outputs
            .iter()
            .filter(|output| common.contains(output.name.as_str()))
            .cloned(),
    );
    let mut deck = String::new();
    for (index, part) in cut[0].shared.iter().enumerate() {
        deck.push_str(part);
        if index + 1 == cut[0].shared.len() {
            break;
        }
        for (position, found) in cut.iter().enumerate() {
            let member = format!("{written_to}{}", deck_words::member(position));
            deck.push_str(&found.own[index].replace(&written_to, &member));
        }
    }
    Ok((
        SessionRequest {
            deck,
            spiceinit: first.spiceinit.clone(),
            outputs,
        },
        shared_outputs,
    ))
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|cause| Error(format!("can't read {}: {cause}", path.display())))
}

fn decode<M: Message + Default>(path: &Path) -> Result<M, Error> {
    M::decode(read(path)?.as_slice())
        .map_err(|cause| Error(format!("can't parse {}: {cause}", path.display())))
}

/// Writes `request` as `digest` in `directory`, where it may already be,
/// with the same bytes.
fn write(directory: &Path, digest: &str, request: &SessionRequest) -> Result<(), Error> {
    let target = directory.join(format!("{digest}.binpb"));
    let payload = request.encode_to_vec();
    if target.exists() && read(&target)? != payload {
        return error("simulation request digest collision");
    }
    fs::write(&target, payload)
        .map_err(|cause| Error(format!("can't write {}: {cause}", target.display())))
}

/// Writes, in `plots`, an empty marker `<digest>/<output's name>` of each of
/// `request`'s outputs that isn't text, a plot, by which the solver's
/// template declares each plot's file of the session `digest` before its
/// kernel runs (simulation.bzl's `_solve`): a member's under its
/// `m<position>_` name, and the plots that the members share under their
/// own, as the request names them. A request of no plot has no directory.
fn mark(plots: &Path, digest: &str, request: &SessionRequest) -> Result<(), Error> {
    let directory = plots.join(digest);
    for output in request.outputs.iter().filter(|output| !output.text) {
        fs::create_dir_all(&directory)
            .map_err(|cause| Error(format!("can't make {}: {cause}", directory.display())))?;
        let marker = directory.join(&output.name);
        fs::write(&marker, b"")
            .map_err(|cause| Error(format!("can't write {}: {cause}", marker.display())))?;
    }
    Ok(())
}

/// Whether `name` is one entry's of a directory: not empty, `.` or `..`, and
/// without a separator or a NUL, so that joined onto a directory it names an
/// entry of it.
fn entry_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// The files of `directory`, in the order of their names.
fn files(directory: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = fs::read_dir(directory)
        .map_err(|cause| Error(format!("can't list {}: {cause}", directory.display())))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|cause| Error(format!("can't list {}: {cause}", directory.display())))?;
        names.push(entry.file_name());
    }
    names.sort();
    Ok(names.into_iter().map(|name| directory.join(name)).collect())
}

/// A stage's plan, in `manifest`, merged, and the solver sessions of its
/// requests, in `directory`, in `output`: a request alone, or a session for
/// several that share their lines, which the plan's `combined` records
/// with those of the earlier stages; but those of sessions that simulate
/// with the models that deal mismatch (`PreparedSession.mismatch_models`)
/// in `mismatch_output`, whose solvers take that copy of the models,
/// merged alike apart from the others; a request that sessions simulate
/// with both is in both. Where `plots` is given, it is made, though no
/// session has a plot, and holds a marker of each plot of each session
/// written, of either models (`mark`). It holds one request at a time, and
/// then one session's: a stage's requests can be hundreds of megabytes.
pub fn merge(
    manifest: &Path,
    directory: &Path,
    output: &Path,
    mismatch_output: Option<&Path>,
    plots: Option<&Path>,
) -> Result<Preparation, Error> {
    let plan = decode::<Preparation>(manifest)?;
    let invocations = &plan.invocations;
    let ids: BTreeSet<&str> = invocations.iter().map(|item| item.id.as_str()).collect();
    if ids.len() != invocations.len() {
        return error("duplicate planning invocation ownership");
    }
    let mut result = Preparation {
        identity: plan.identity.clone(),
        invocations: invocations.clone(),
        ..Default::default()
    };
    result.invocations.sort_by(|a, b| a.id.cmp(&b.id));
    // The digests of the requests that the earlier stages simulated, by
    // whether they simulated with the models that deal mismatch.
    let mut seen: [BTreeSet<String>; 2] = [
        plan.seen_requests.iter().cloned().collect(),
        plan.seen_mismatch_requests.iter().cloned().collect(),
    ];
    // By its digest, the models that the sessions simulate each request
    // with, and the length of its deck's lines that it may share a session
    // by and its seams, which every session that names it gives alike.
    let mut named: HashMap<&str, BTreeSet<bool>> = HashMap::new();
    let mut shared: HashMap<&str, (u32, &[u32])> = HashMap::new();
    for invocation in invocations {
        for session in &invocation.sessions {
            named
                .entry(&session.digest)
                .or_default()
                .insert(session.mismatch_models);
            let layout = (session.shared, session.seams.as_slice());
            if *shared.entry(&session.digest).or_insert(layout) != layout {
                return error(format!(
                    "sessions of {} share different lines",
                    session.digest
                ));
            }
        }
    }
    let outputs = [Some(output), mismatch_output];
    for made in outputs.iter().chain([&plots]).flatten() {
        fs::create_dir_all(made)
            .map_err(|cause| Error(format!("can't make {}: {cause}", made.display())))?;
    }
    let mut fresh: [BTreeSet<String>; 2] = Default::default();
    // The requests that may share a session, by their models and digests:
    // what they share and where each is.
    let mut keys: [BTreeMap<String, Option<String>>; 2] = Default::default();
    let mut paths: HashMap<String, PathBuf> = HashMap::new();
    for path in files(directory)? {
        let request: SessionRequest = decode(&path)?;
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        if stem != digest(&request) {
            return error(format!(
                "invalid simulation request identity {}",
                path.display()
            ));
        }
        // Each output is a file of its session's directory, and a plot's
        // marker one of the markers' (`mark`): a name that isn't one entry's
        // would lead out of them, refused before anything is written.
        if let Some(output) = request
            .outputs
            .iter()
            .find(|output| !entry_name(&output.name))
        {
            return error(format!(
                "invalid simulation output name {:?} in {}",
                output.name,
                path.display()
            ));
        }
        let Some(models) = named.get(stem.as_str()) else {
            return error(format!("no planned session simulates {}", path.display()));
        };
        for &dealt in models {
            if seen[usize::from(dealt)].contains(&stem) {
                continue;
            }
            if outputs[usize::from(dealt)].is_none() {
                return error(format!(
                    "{} needs the models that deal mismatch",
                    path.display()
                ));
            }
            fresh[usize::from(dealt)].insert(stem.clone());
            let (length, seams) = shared[stem.as_str()];
            keys[usize::from(dealt)].insert(stem.clone(), key(&request, length, seams)?);
            paths.insert(stem.clone(), path.clone());
        }
    }
    let mut combined: Vec<CombinedSession> = Vec::new();
    for (dealt, keys) in keys.iter().enumerate() {
        // A request needs its models' output, which the loop above checks.
        let Some(into) = outputs[dealt] else {
            continue;
        };
        for members in sessions(keys) {
            let requests = members
                .iter()
                .map(|digest| decode::<SessionRequest>(&paths[digest]))
                .collect::<Result<Vec<_>, _>>()?;
            if members.len() == 1 {
                write(into, &members[0], &requests[0])?;
                if let Some(plots) = plots {
                    mark(plots, &members[0], &requests[0])?;
                }
                continue;
            }
            let (session, shared_outputs) = combined_request(
                &requests
                    .into_iter()
                    .zip(&members)
                    .map(|(request, digest)| {
                        let (length, seams) = shared[digest.as_str()];
                        (request, length, seams.to_vec())
                    })
                    .collect::<Vec<_>>(),
            )?;
            let digest = digest(&session);
            write(into, &digest, &session)?;
            if let Some(plots) = plots {
                mark(plots, &digest, &session)?;
            }
            combined.push(CombinedSession {
                digest,
                members,
                mismatch_models: dealt == 1,
                shared_outputs,
            });
        }
    }
    for (dealt, digests) in fresh.into_iter().enumerate() {
        seen[dealt].extend(digests);
    }
    // The earlier stages' sessions, which the plan carries on, then this
    // stage's.
    result.combined = plan.combined;
    result.combined.extend(combined);
    let [pdk, dealt] = seen;
    result.seen_requests = pdk.into_iter().collect();
    result.seen_mismatch_requests = dealt.into_iter().collect();
    Ok(result)
}
