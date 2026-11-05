//! Merges a stage's planning batches into one plan and its solver sessions.
//!
//! A sky130A session is almost all loading the models, about 1 s of CPU,
//! where an operating point takes milliseconds. So the requests of a stage
//! whose decks share every line up to what they save, which differ only in
//! their testbenches' own sources' DC values (a corner's supplies, or a
//! test's DC inputs at them), simulate in one session (`key`, `sessions`),
//! which `combined_request` writes: their shared lines, then each request's
//! own, which set its sources by `alter` and run its analyses. Only decks
//! of operating points and AC analyses without Monte Carlo seeds share any
//! (`_Simulator.shares` in ic/ledare/sim/simulator.py), and each of them
//! sets its sources so, alone or not: ngspice carries no state from one
//! request's analyses to the next's that moves a result, so a request's
//! results are the same, to the bit, whatever shares its session. The plans
//! name each session of several with its requests (`Preparation.combined`),
//! by which `Results` (ic/ledare/spec/preparation.py) reads a request's
//! result from its session's.
//!
//! What this writes is in the key of every solver action, so it writes the
//! bytes that the Python merging that it replaced wrote, to the bit
//! (merge_test.py): protobuf's deterministic encoding, which prost's is for
//! these messages (no maps, no packed fields, each message's fields
//! declared in the order of their numbers), and a deck's shared length
//! counted in characters (code points), as Python counted it, not in bytes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use preparation_proto::ledare::spec::{CombinedSession, Preparation};
use prost::Message;
use session_proto::ledare::sim::{Output, SessionRequest};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

/// The placeholder for the directory that a deck writes its outputs to
/// (`kernel.OUTPUT` in ic/ledare/sim/kernel.py).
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
/// (`PreparedSession.shared`): a digest of those lines and of its
/// `.spiceinit`; None for a request that simulates alone (`shared` 0).
pub fn key(request: &SessionRequest, shared: u32) -> Result<Option<String>, Error> {
    if shared == 0 {
        return Ok(None);
    }
    let deck = &request.deck;
    let at = offset(deck, shared as usize);
    match at {
        Some(at) if at < deck.len() && ends_line(deck, at) => {
            let mut found = Sha256::new();
            found.update(&deck.as_bytes()[..at]);
            for line in &request.spiceinit {
                found.update(b"\0");
                found.update(line.as_bytes());
            }
            Ok(Some(hex(&found.finalize())))
        }
        _ => error(format!("a deck can't share its first {shared} characters")),
    }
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

/// The lines of `request`'s deck after its `shared` ones, which set its
/// sources and run its analyses, without the deck's end.
fn own(request: &SessionRequest, shared: u32) -> Result<&str, Error> {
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
    Ok(&deck[at..deck.len() - END.len()])
}

/// One solver session of `members`, each a request and the length of its
/// deck's lines that they all share (`_Simulator.shared_request`): those
/// lines once, then each request's own, in their order, which set its
/// sources and run its analyses, the request at position k writing its
/// outputs as "m<k>_<name>" (`member_result` in simulator.py).
pub fn combined_request(members: &[(SessionRequest, u32)]) -> Result<SessionRequest, Error> {
    let (first, length) = &members[0];
    let shared = prefix(&first.deck, *length as usize);
    let mut deck = String::from(shared);
    let mut outputs: Vec<Output> = Vec::new();
    let written_to = format!("{OUTPUT}/");
    for (position, (request, length)) in members.iter().enumerate() {
        if prefix(&request.deck, *length as usize) != shared {
            return error("requests of a session share different lines");
        }
        let lines = own(request, *length)?;
        let written = lines.matches(written_to.as_str()).count();
        if written != request.outputs.len() {
            return error(format!(
                "a deck writes {written} outputs where its request names {}",
                request.outputs.len()
            ));
        }
        let member = format!("m{position}_");
        deck.push_str(&lines.replace(&written_to, &format!("{written_to}{member}")));
        outputs.extend(request.outputs.iter().map(|output| Output {
            name: format!("{member}{}", output.name),
            plot_prefix: output.plot_prefix.clone(),
        }));
    }
    deck.push_str(END);
    Ok(SessionRequest {
        deck,
        spiceinit: first.spiceinit.clone(),
        outputs,
    })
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

/// The batches' plans as one, and the solver sessions of their requests,
/// each request once, in `output`, a session for several that share their
/// lines, which the plan's `combined` records with those of the earlier
/// stages, but those of sessions that simulate with the models that deal
/// mismatch (`PreparedSession.mismatch_models`) in `mismatch_output`, whose
/// solvers take that copy of the models, each alone; a request that
/// sessions simulate with both is in both. It holds one request at a time,
/// and then one session's: a stage's requests can be hundreds of megabytes.
pub fn merge(
    manifests: &[PathBuf],
    directories: &[PathBuf],
    output: &Path,
    mismatch_output: Option<&Path>,
) -> Result<Preparation, Error> {
    let plans = manifests
        .iter()
        .map(|path| decode::<Preparation>(path))
        .collect::<Result<Vec<_>, _>>()?;
    let identities: BTreeSet<&str> = plans.iter().map(|plan| plan.identity.as_str()).collect();
    if identities.len() != 1 {
        return error("inconsistent planning batch identities");
    }
    let invocations: Vec<_> = plans.iter().flat_map(|plan| &plan.invocations).collect();
    let ids: BTreeSet<&str> = invocations.iter().map(|item| item.id.as_str()).collect();
    if ids.len() != invocations.len() {
        return error("duplicate planning invocation ownership");
    }
    let mut result = Preparation {
        identity: plans[0].identity.clone(),
        ..Default::default()
    };
    result.invocations = invocations.iter().map(|&item| item.clone()).collect();
    result.invocations.sort_by(|a, b| a.id.cmp(&b.id));
    // The digests of the requests that the earlier stages simulated, by
    // whether they simulated with the models that deal mismatch.
    let mut seen: [BTreeSet<String>; 2] = Default::default();
    for plan in &plans {
        seen[0].extend(plan.seen_requests.iter().cloned());
        seen[1].extend(plan.seen_mismatch_requests.iter().cloned());
    }
    // By its digest, the models that the sessions simulate each request
    // with, and the length of its deck's lines that it may share a session
    // by, which every session that names it gives alike.
    let mut named: HashMap<&str, BTreeSet<bool>> = HashMap::new();
    let mut shared: HashMap<&str, u32> = HashMap::new();
    for invocation in &invocations {
        for session in &invocation.sessions {
            named
                .entry(&session.digest)
                .or_default()
                .insert(session.mismatch_models);
            if *shared.entry(&session.digest).or_insert(session.shared) != session.shared {
                return error(format!(
                    "sessions of {} share different lines",
                    session.digest
                ));
            }
        }
    }
    let outputs = [Some(output), mismatch_output];
    for directory in outputs.iter().flatten() {
        fs::create_dir_all(directory)
            .map_err(|cause| Error(format!("can't make {}: {cause}", directory.display())))?;
    }
    let mut fresh: [BTreeSet<String>; 2] = Default::default();
    // The requests that may share a session, by digest: what they share
    // and where each is.
    let mut keys: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut paths: HashMap<String, PathBuf> = HashMap::new();
    for directory in directories {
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
            let Some(models) = named.get(stem.as_str()) else {
                return error(format!("no planned session simulates {}", path.display()));
            };
            for &dealt in models {
                if seen[usize::from(dealt)].contains(&stem) {
                    continue;
                }
                let Some(into) = outputs[usize::from(dealt)] else {
                    return error(format!(
                        "{} needs the models that deal mismatch",
                        path.display()
                    ));
                };
                fresh[usize::from(dealt)].insert(stem.clone());
                if dealt {
                    write(into, &stem, &request)?;
                } else {
                    keys.insert(stem.clone(), key(&request, shared[stem.as_str()])?);
                    paths.insert(stem.clone(), path.clone());
                }
            }
        }
    }
    let mut combined: Vec<CombinedSession> = Vec::new();
    for members in sessions(&keys) {
        let requests = members
            .iter()
            .map(|digest| decode::<SessionRequest>(&paths[digest]))
            .collect::<Result<Vec<_>, _>>()?;
        if members.len() == 1 {
            write(output, &members[0], &requests[0])?;
            continue;
        }
        let session = combined_request(
            &requests
                .into_iter()
                .zip(&members)
                .map(|(request, digest)| (request, shared[digest.as_str()]))
                .collect::<Vec<_>>(),
        )?;
        let digest = digest(&session);
        write(output, &digest, &session)?;
        combined.push(CombinedSession { digest, members });
    }
    for (dealt, digests) in fresh.into_iter().enumerate() {
        seen[dealt].extend(digests);
    }
    // The earlier stages' sessions, each once, where it first is, as a
    // Python dict keeps them.
    let mut earlier: Vec<CombinedSession> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for session in plans.iter().flat_map(|plan| &plan.combined) {
        match at.get(&session.digest) {
            Some(&index) => earlier[index] = session.clone(),
            None => {
                at.insert(session.digest.clone(), earlier.len());
                earlier.push(session.clone());
            }
        }
    }
    result.combined = earlier;
    result.combined.extend(combined);
    let [pdk, dealt] = seen;
    result.seen_requests = pdk.into_iter().collect();
    result.seen_mismatch_requests = dealt.into_iter().collect();
    Ok(result)
}
