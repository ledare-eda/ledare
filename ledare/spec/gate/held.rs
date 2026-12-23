// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The held-equal listing (held.proto): what step 6 of
//! proposals/done/pdk_packages.md holds equal of the pools across a change of
//! their results' format, listed of the format of step 6 (`held_pool`) and
//! compared by place (`compare_held`) (docs/internal/simulations.md, "The
//! held-equal listing").
//!
//! Of this format, a pool's stage is its plan, `stage_<n>_plan.binpb`, whose
//! invocations' history names the stage's simulations by their positions in
//! its file of simulations, `simulations_<n>.binpb`; the index that the
//! PDK's compile program wrote of them, `compiled_<n>.binpb`, which places
//! each simulation in its member and each member in its session, of its set,
//! named by its request's SHA-256; each session's request, in the ngspice
//! simulator's format, in `<set>_requests_<n>`; and each session's result, a
//! directory of its `session.binpb` and its plots' Arrow files, which the
//! build gives. The last stage plans nothing, and its round compiles
//! nothing. The lister reads them all, and of each plot gives each column
//! the identity that its request's table gives the label that names it. Of
//! each simulation it lists what the index points it at, its member's
//! session, each file that it reads, at the place that it reads it as, and
//! its bindings, which it holds to its session's deck as the gate's resolver
//! reads it (`held_simulation`), so that a wrong pointer fails the gate.
//!
//! The listing of the format before (format 1), of each stage's merged plan,
//! its requests and its results, whose columns the gate's own resolver named
//! (resolve.rs), was written by this lister's version of that commit.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use compile_rust_proto::ledare::sim::{Fixture, Simulation};
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{
    HeldColumn, HeldCount, HeldDevice, HeldDevices, HeldFile, HeldKind, HeldNetlisted, HeldPlace,
    HeldPlot, HeldPool, HeldRead, HeldRecord, HeldSeeds, HeldSession, HeldSimulation, HeldStage,
    HeldTable, PoolKind,
};
use index_rust_proto::ledare::sim::{Bindings, Bound, Compiled, Located, Member};
use pool_gate_resolve::{Cells, Deck, Role as ResolvedRole, TerminalCard};
use preparation_rust_proto::ledare::spec::Preparation;
use request_rust_proto::ledare::toolbox::ngspice::{SessionRequest, Table, output};
use result_rust_proto::ledare::sim::{Devices, Record};
use session_buffa_proto::ledare::sim::SessionResult;
use sha2::{Digest, Sha256};
use simulations_rust_proto::ledare::sim::StageSimulations;
use waveforms_read::{Series, Waveforms};

use crate::{CALIBRATION_STATE, decode_plan, plan_without_bound_identity, sha256_hex};

/// The format of the results that a listing of this commit's pools lists:
/// step 6's, of the PDK's compile and solve programs. Format 1 was the
/// merged plans' and the kernel's, before step 6.
pub const HELD_FORMAT: u32 = 2;

/// The format before step 6's, which `compare_held` holds a listing of this
/// format to (`compare_held::cross_format`).
pub const HELD_FORMAT_BEFORE: u32 = 1;

/// The sets of the ngspice simulator: the PDK's own models, and the copy that
/// deals each device's mismatch.
pub const ORDINARY: &str = "ordinary";
pub const MISMATCH: &str = "mismatch";

/// Bazel `--remote_download_regex` of `held`: each stage's plan, simulations,
/// index and requests, and every session's result of the solver target.
pub const HELD_DOWNLOAD_REGEX: &str = r".*/(stage_[0-9]+_plan\.binpb|simulations_[0-9]+\.binpb|compiled_[0-9]+\.binpb|[a-z][a-z0-9]*_requests_[0-9]+(/.*)?)$|.*/ledare/sim/sessions/solve/[a-z][a-z0-9]*_results/.*";

/// The order of a stage's sets: the simulator's two, as the listing before
/// listed them, then any other by its name.
fn set_order(set: &str) -> (u8, &str) {
    match set {
        ORDINARY => (0, ""),
        MISMATCH => (1, ""),
        other => (2, other),
    }
}

/// A session that a stage simulated, as its index names it: its set, its
/// name, the SHA-256 of its request, and its members' keys and their indexes
/// in the index, in their ranks' order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageSession {
    pub set: String,
    pub name: String,
    pub members: Vec<String>,
    pub indexes: Vec<usize>,
}

/// A canonical decimal number's value: `0`, or digits without a leading 0.
fn number(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if text.len() > 1 && text.starts_with('0') {
        return None;
    }
    text.parse().ok()
}

/// The rank that the file `name` of a simulation's outputs gives its member
/// in its session: of a session of several, its prefix `m<rank>_`, as the
/// compile program names a member's own outputs; none of an unprefixed name.
fn rank_of(name: &str) -> Option<u32> {
    let (prefix, _) = name.strip_prefix('m')?.split_once('_')?;
    number(prefix)
}

/// The sessions that the stage of `compiled` simulated: those of the members
/// that it compiled first, each of its set and name, its members in the
/// ranks that their simulations' outputs give them, of each set, the
/// simulator's first, in the order of their members' keys, as the listing
/// before ordered them. Refused: a member of no simulation of the stage, or
/// two members of one rank.
pub fn stage_sessions(compiled: &Compiled) -> Result<Vec<StageSession>, String> {
    let mut ranks: HashMap<usize, u32> = HashMap::new();
    for located in &compiled.simulations {
        let file = located
            .outputs
            .as_option()
            .and_then(|outputs| outputs.analyses.first())
            .map(String::as_str)
            .unwrap_or("");
        ranks
            .entry(located.member as usize)
            .or_insert_with(|| rank_of(file).unwrap_or(0));
    }
    let mut grouped: BTreeMap<(String, String), BTreeMap<u32, usize>> = BTreeMap::new();
    for (index, member) in compiled.members.iter().enumerate() {
        if member.stage != compiled.stage {
            continue;
        }
        let rank = *ranks.get(&index).ok_or_else(|| {
            format!(
                "the member {} of the stage has no simulation of it",
                member.key
            )
        })?;
        let found = grouped
            .entry((member.set.clone(), member.session.clone()))
            .or_default();
        if found.insert(rank, index).is_some() {
            return Err(format!(
                "session {}: two members of rank {rank}",
                member.session
            ));
        }
    }
    let mut sessions: Vec<StageSession> = grouped
        .into_iter()
        .map(|((set, name), by_rank)| {
            let indexes: Vec<usize> = by_rank.into_values().collect();
            StageSession {
                set,
                name,
                members: indexes
                    .iter()
                    .map(|&index| compiled.members[index].key.clone())
                    .collect(),
                indexes,
            }
        })
        .collect();
    sessions.sort_by(|a, b| {
        set_order(&a.set)
            .cmp(&set_order(&b.set))
            .then_with(|| a.members.cmp(&b.members))
    });
    Ok(sessions)
}

/// Where the output `name` of a session of `members` members is in it: of a
/// session of several, a member's own by the prefix `m<rank>_`, or one that
/// its members share, which has none; then what it is by its name, as the
/// compile program names it: `<seed>_<k>.raw`, `<seed>_<k>_noise.raw`,
/// `<seed>_op.raw`, `<seed>_devices.show`, or `stress_<seed>.show` and
/// `stress_<seed>n.show`. The names are those that the deck compiler gave
/// before step 6, which the listing before placed alike.
pub fn place_of(name: &str, session: &str, members: usize) -> Result<HeldPlace, String> {
    let refused = || format!("session {session}: no output that the gate reads: {name:?}");
    let (rank, shared, own) = if members > 1 {
        match name
            .strip_prefix('m')
            .and_then(|rest| rest.split_once('_'))
            .and_then(|(prefix, rest)| Some((number(prefix)?, rest)))
        {
            Some((rank, rest)) if (rank as usize) < members => (rank, false, rest),
            Some(_) => return Err(refused()),
            None => (0, true, name),
        }
    } else {
        (0, false, name)
    };
    let place = |kind: HeldKind, seed: u32, analysis: u32, negated: bool| HeldPlace {
        kind: EnumValue::from(kind),
        seed,
        analysis,
        negated,
        shared,
        rank,
        ..Default::default()
    };
    if let Some(tag) = own
        .strip_prefix("stress_")
        .and_then(|rest| rest.strip_suffix(".show"))
    {
        let (seed, negated) = match tag.strip_suffix('n') {
            Some(seed) => (seed, true),
            None => (tag, false),
        };
        let seed = number(seed).ok_or_else(refused)?;
        return Ok(place(HeldKind::READ_BACK, seed, 0, negated));
    }
    // Only a read-back is shared by a session's members.
    if shared {
        return Err(refused());
    }
    if let Some(seed) = own.strip_suffix("_devices.show") {
        return Ok(place(
            HeldKind::DEVICES,
            number(seed).ok_or_else(refused)?,
            0,
            false,
        ));
    }
    let stem = own.strip_suffix(".raw").ok_or_else(refused)?;
    if let Some(seed) = stem.strip_suffix("_op") {
        return Ok(place(
            HeldKind::CAPTURE,
            number(seed).ok_or_else(refused)?,
            0,
            false,
        ));
    }
    let (kind, stem) = match stem.strip_suffix("_noise") {
        Some(stem) => (HeldKind::NOISE_TOTALS, stem),
        None => (HeldKind::ANALYSIS, stem),
    };
    let (seed, analysis) = stem.split_once('_').ok_or_else(refused)?;
    Ok(place(
        kind,
        number(seed).ok_or_else(refused)?,
        number(analysis).ok_or_else(refused)?,
        false,
    ))
}

/// The kind of `place`, refusing an unknown one.
fn kind_of(place: &HeldPlace) -> HeldKind {
    match place.kind {
        EnumValue::Known(kind) => kind,
        EnumValue::Unknown(_) => HeldKind::HELD_KIND_UNSPECIFIED,
    }
}

/// The SHA-256 of `values`, each as the eight bytes of its bits,
/// little-endian.
fn values_sha256(series: &Series) -> Vec<u8> {
    let mut hasher = Sha256::new();
    for slice in series.slices() {
        hash_values(&mut hasher, slice);
    }
    hasher.finalize().to_vec()
}

#[cfg(target_endian = "little")]
fn hash_values(hasher: &mut Sha256, values: &[f64]) {
    // SAFETY: an f64 is eight bytes with no padding, any of which a u8 may
    // hold, and a u8's alignment is 1; on a little-endian machine they are
    // its bits' bytes in the listing's order. The slice lives as long as
    // `values`, which it borrows.
    let bytes = unsafe {
        std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values))
    };
    hasher.update(bytes);
}

#[cfg(not(target_endian = "little"))]
fn hash_values(hasher: &mut Sha256, values: &[f64]) {
    for value in values {
        hasher.update(value.to_le_bytes());
    }
}

/// What a pool's listing holds once of its sessions' files: each distinct
/// table of a plot's columns, and each distinct device of a listing, by its
/// encoding.
#[derive(Default)]
pub struct PoolTables {
    tables: Vec<HeldTable>,
    by_table: HashMap<Vec<u8>, u32>,
    devices: Vec<HeldDevice>,
    by_device: HashMap<Vec<u8>, u32>,
}

impl PoolTables {
    fn table(&mut self, table: HeldTable) -> u32 {
        let key = table.encode_to_vec();
        *self.by_table.entry(key).or_insert_with(|| {
            self.tables.push(table);
            (self.tables.len() - 1) as u32
        })
    }

    fn device(&mut self, device: HeldDevice) -> u32 {
        let key = device.encode_to_vec();
        *self.by_device.entry(key).or_insert_with(|| {
            self.devices.push(device);
            (self.devices.len() - 1) as u32
        })
    }
}

/// The plot of `path`, a session's plot of the output `role` whose vectors
/// `table` names: each column by the identity that the table gives its
/// label, its table among its pool's `tables`.
fn held_plot(
    path: &Path,
    role: &str,
    table: &Table,
    tables: &mut PoolTables,
) -> Result<HeldPlot, String> {
    // SAFETY: a Bazel output, which no build modifies while `held` reads it:
    // `held` reads after its build, and its users run no other build in its
    // output base meanwhile (docs/internal/simulations.md).
    let plot = unsafe { Waveforms::open(path) }.map_err(|e| format!("{}: {e}", path.display()))?;
    let name = plot.plot().to_string();
    if name != role {
        return Err(format!(
            "{}: its plot {name:?} isn't its output's, of {role:?}",
            path.display()
        ));
    }
    let mut by_label: HashMap<String, (&str, &vector_rust_proto::ledare::sim::Vector)> =
        HashMap::new();
    for named in &table.vectors {
        let Some(vector) = named.vector.as_option() else {
            return Err(format!(
                "{}: its table names {} with no vector",
                path.display(),
                named.ngspice
            ));
        };
        let label = sim_label::label(&vector.quantity, &vector.path)
            .map_err(|e| format!("{}: {}: {e}", path.display(), named.ngspice))?;
        by_label.insert(label, (named.ngspice.as_str(), vector));
    }
    let mut columns = Vec::with_capacity(plot.columns().len());
    for column in plot.columns() {
        let (ngspice, vector) = by_label.get(&column.name).ok_or_else(|| {
            format!(
                "{}: its column {} is no vector of its table",
                path.display(),
                column.name
            )
        })?;
        columns.push(HeldColumn {
            quantity: vector.quantity.clone(),
            path: vector.path.clone(),
            kind: column.kind.clone(),
            unit: column.unit.clone(),
            part: column
                .part
                .map(|part| part.as_str().to_string())
                .unwrap_or_default(),
            written: (*ngspice).to_string(),
            ..Default::default()
        });
    }
    let table = tables.table(HeldTable {
        role: role.to_string(),
        columns,
        ..Default::default()
    });
    let mut values = Vec::with_capacity(plot.columns().len());
    for index in 0..plot.columns().len() {
        let series = plot
            .column(index)
            .map_err(|e| format!("{}: column {index}: {e}", path.display()))?;
        values.push(values_sha256(&series));
    }
    Ok(HeldPlot {
        plot: name,
        role: role.to_string(),
        table,
        points: plot.points() as u64,
        values,
        ..Default::default()
    })
}

/// A captured operating point's listing, `found`, each device by the card
/// that holds it, among its pool's `tables`.
fn held_devices(found: &Devices, tables: &mut PoolTables) -> HeldDevices {
    let mut held = HeldDevices {
        solved: found.solved,
        ..Default::default()
    };
    for device in &found.devices {
        let mut hasher = Sha256::new();
        for value in &device.values {
            match value.value {
                Some(value) => {
                    hasher.update([1u8]);
                    hasher.update(value.to_le_bytes());
                }
                None => hasher.update([0u8]),
            }
        }
        held.values.push(hasher.finalize().to_vec());
        held.devices.push(tables.device(HeldDevice {
            card: device.card.clone(),
            piece: device.piece.clone(),
            device_class: device.device_class.clone(),
            kind: device.kind.clone(),
            model: device.model.clone(),
            quantities: device.values.iter().map(|v| v.quantity.clone()).collect(),
            ..Default::default()
        }));
    }
    held
}

/// The SHA-256 of `lines`, each after a NUL byte, as the merge's `key` of a
/// session reads a `.spiceinit`'s lines (ledare/toolbox/ngspice/merge).
fn lines_sha256(lines: &[String]) -> String {
    let mut text = Vec::new();
    for line in lines {
        text.push(0u8);
        text.extend_from_slice(line.as_bytes());
    }
    sha256_hex(&text)
}

/// The record `name` of `records`, the session's, as the listing holds it at
/// `place`.
fn held_record(
    records: &HashMap<&str, &Record>,
    name: &str,
    place: HeldPlace,
    whole: bool,
    session: &str,
) -> Result<HeldRecord, String> {
    let record = records
        .get(name)
        .ok_or_else(|| format!("session {session}: no record {name:?} in its result"))?;
    Ok(HeldRecord {
        place: MessageField::some(place),
        whole,
        unread: record.unread.clone(),
        counts: record
            .counts
            .iter()
            .map(|count| HeldCount {
                name: count.name.clone(),
                count: count.count,
                ..Default::default()
            })
            .collect(),
        scales: record
            .values
            .iter()
            .filter(|values| values.name == "scale")
            .flat_map(|values| values.values.iter().filter_map(|value| value.value))
            .collect(),
        problems: record.problems.clone(),
        ..Default::default()
    })
}

/// The records of `session`'s read-backs, as its members' index entries name
/// them in its result's `records`: its whole netlist's, then each seed's, a
/// record that its members share once, each by its place. Refused: members
/// that name the whole netlist's record apart, or a seed's record of one
/// place two.
fn held_records(
    session: &StageSession,
    members: &[&Member],
    records: &HashMap<&str, &Record>,
) -> Result<(Vec<HeldRecord>, RecordPlaces), String> {
    let several = members.len() > 1;
    let place = |seed: u32, shared: bool, rank: u32| HeldPlace {
        kind: EnumValue::from(HeldKind::READ_BACK),
        seed,
        shared,
        rank,
        ..Default::default()
    };
    let mut wholes: BTreeSet<&str> = BTreeSet::new();
    let mut seeded: BTreeMap<(bool, u32, u32), &str> = BTreeMap::new();
    for (rank, member) in members.iter().enumerate() {
        if let Some(whole) = member.whole.as_option() {
            wholes.insert(whole.record.as_str());
        }
        for covered in &member.records {
            let key = (
                covered.shared,
                if covered.shared { 0 } else { rank as u32 },
                covered.seed,
            );
            if let Some(other) = seeded.insert(key, covered.record.as_str())
                && other != covered.record
            {
                return Err(format!(
                    "session {}: seed {}'s records {other:?} and {:?} of one place",
                    session.name, covered.seed, covered.record
                ));
            }
        }
    }
    if wholes.len() > 1 {
        return Err(format!(
            "session {}: its members name the whole netlist's record apart",
            session.name
        ));
    }
    let mut held = Vec::with_capacity(wholes.len() + seeded.len());
    let mut placed = RecordPlaces::new();
    for whole in wholes {
        held.push(held_record(
            records,
            whole,
            place(0, several, 0),
            true,
            &session.name,
        )?);
        placed.insert(whole.to_string(), (place(0, several, 0), true));
    }
    for ((shared, rank, seed), name) in seeded {
        held.push(held_record(
            records,
            name,
            place(seed, shared, rank),
            false,
            &session.name,
        )?);
        placed.insert(name.to_string(), (place(seed, shared, rank), false));
    }
    Ok((held, placed))
}

/// The records of a session's read-backs that its members name, each by its
/// name in the session's result: its place, and whether it is the whole
/// netlist's.
type RecordPlaces = HashMap<String, (HeldPlace, bool)>;

/// What the lister reads of a session of this format: `session`, of the
/// members `members`, its request in `request`, and its result in `result`,
/// the directory of its `session.binpb` and its plots' files; its plots'
/// tables and its listings' devices among its pool's `tables`; and its
/// read-backs' records. With it, what its request states of its netlist's
/// MOSFETs and fingers.
pub fn held_session(
    session: &StageSession,
    members: &[&Member],
    request: &Path,
    result: &Path,
    tables: &mut PoolTables,
) -> Result<(HeldSession, u32, u32, SessionNames), String> {
    let bytes =
        std::fs::read(request).map_err(|e| format!("can't read {}: {e}", request.display()))?;
    if sha256_hex(&bytes) != session.name {
        return Err(format!(
            "{}: its bytes aren't the session's name {}",
            request.display(),
            session.name
        ));
    }
    let request: SessionRequest = build_decode::decode(&bytes)
        .map_err(|e| format!("can't decode {}: {e}", request.display()))?;
    // The session's deck as the resolver reads it, of which its simulations'
    // bindings are checked (`held_simulation`).
    let deck = Deck::parse(&request.deck)
        .map_err(|e| format!("session {}: its deck: {e}", session.name))?;
    let mut results: HashMap<String, String> = HashMap::new();
    let mut plot_tables: HashMap<String, usize> = HashMap::new();
    for given in &request.outputs {
        if given.kind.as_known() == Some(output::Kind::PLOT) {
            plot_tables.insert(given.name.clone(), given.table as usize);
        }
        if given.kind.as_known() != Some(output::Kind::READ_BACK)
            && results
                .insert(given.result.clone(), given.name.clone())
                .is_some()
        {
            return Err(format!(
                "session {}: two outputs' results are {:?}",
                session.name, given.result
            ));
        }
    }
    let found = result.join("session.binpb");
    let bytes =
        std::fs::read(&found).map_err(|e| format!("can't read {}: {e}", found.display()))?;
    let outcome: SessionResult = build_decode::decode(&bytes)
        .map_err(|e| format!("can't decode {}: {e}", found.display()))?;
    if outcome.request_digest != session.name {
        return Err(format!(
            "{}: the result of {}, not of {}",
            found.display(),
            outcome.request_digest,
            session.name
        ));
    }
    let mut listings: HashMap<&str, &Devices> = HashMap::new();
    for devices in &outcome.devices {
        if listings.insert(devices.name.as_str(), devices).is_some() {
            return Err(format!(
                "{}: two listings {:?}",
                found.display(),
                devices.name
            ));
        }
    }
    let mut records: HashMap<&str, &Record> = HashMap::new();
    for record in &outcome.records {
        if records.insert(record.name.as_str(), record).is_some() {
            return Err(format!(
                "{}: two records {:?}",
                found.display(),
                record.name
            ));
        }
    }
    let mut files = Vec::with_capacity(request.outputs.len());
    let mut seeds: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); session.members.len()];
    for given in &request.outputs {
        let place = place_of(&given.name, &session.name, session.members.len())?;
        let kind = kind_of(&place);
        let declared = given.kind.as_known();
        let expected = match kind {
            HeldKind::ANALYSIS | HeldKind::NOISE_TOTALS | HeldKind::CAPTURE => output::Kind::PLOT,
            HeldKind::DEVICES => output::Kind::LISTING,
            _ => output::Kind::READ_BACK,
        };
        if declared != Some(expected) {
            return Err(format!(
                "session {}: its output {:?} is of kind {:?}, where its name is of {expected:?}",
                session.name, given.name, given.kind
            ));
        }
        if kind == HeldKind::ANALYSIS && !place.shared {
            seeds[place.rank as usize].insert(place.seed);
        }
        let content = match expected {
            output::Kind::PLOT => {
                let table = request.tables.get(given.table as usize).ok_or_else(|| {
                    format!(
                        "session {}: its output {:?} names table {}, of {}",
                        session.name,
                        given.name,
                        given.table,
                        request.tables.len()
                    )
                })?;
                Content::Plot(Box::new(held_plot(
                    &result.join(&given.result),
                    &given.role,
                    table,
                    tables,
                )?))
            }
            output::Kind::LISTING => {
                let devices = listings
                    .get(given.result.as_str())
                    .ok_or_else(|| format!("{}: no listing {:?}", found.display(), given.result))?;
                Content::Devices(Box::new(held_devices(devices, tables)))
            }
            // A read-back's file is its seed's record's, which `records`
            // lists; the solve program keeps nothing else of it.
            _ => Content::ReadBack(Box::default()),
        };
        files.push(HeldFile {
            place: MessageField::some(place),
            name: given.name.clone(),
            content: Some(content),
            ..Default::default()
        });
    }
    let (mosfets, fingers) = request
        .read_back
        .as_option()
        .map_or((0, 0), |found| (found.mosfets, found.fingers));
    let (records, record_places) = held_records(session, members, &records)?;
    let names = SessionNames {
        results,
        deck,
        tables: request.tables.clone(),
        plot_tables,
        records: record_places,
    };
    Ok((
        HeldSession {
            set: session.set.clone(),
            members: session.members.clone(),
            seeds: seeds
                .into_iter()
                .map(|seeds| HeldSeeds {
                    seeds: seeds.into_iter().collect(),
                    ..Default::default()
                })
                .collect(),
            deck_sha256: sha256_hex(request.deck.as_bytes()),
            spiceinit_sha256: lines_sha256(&request.spiceinit),
            outputs: request.outputs.iter().map(|o| o.name.clone()).collect(),
            files,
            records,
            ..Default::default()
        },
        mosfets,
        fingers,
        names,
    ))
}

/// What the lister keeps of a session's request for its simulations' reads
/// and bindings: each output's name by its result's, of every output but a
/// read-back, whose results are records; its deck, as the resolver reads it;
/// and its tables.
pub struct SessionNames {
    results: HashMap<String, String>,
    deck: Deck,
    tables: Vec<Table>,
    /// Each plot's output's table, by the output's name.
    plot_tables: HashMap<String, usize>,
    /// The records of its read-backs that its members name (`held_records`),
    /// of which a simulation that reads it back, of whatever stage, reads
    /// those that its own member's index entry names.
    records: RecordPlaces,
}

/// The order of a simulation's reads: each analysis's plot, then its noise
/// totals, in the order of the analyses, then the capture, its listing, and
/// its read-backs.
fn read_order(place: &HeldPlace) -> (u32, u32, u32) {
    match kind_of(place) {
        HeldKind::ANALYSIS => (0, place.analysis, 0),
        HeldKind::NOISE_TOTALS => (0, place.analysis, 1),
        HeldKind::CAPTURE => (1, 0, 0),
        HeldKind::DEVICES => (2, 0, 0),
        _ => (3, 0, u32::from(place.negated)),
    }
}

/// What `member`'s netlist holds of the stress, as its index states it, with
/// its request's MOSFETs and fingers; none where it reads nothing back and
/// holds none.
fn netlisted(member: &Member, mosfets: u32, fingers: u32) -> Option<HeldNetlisted> {
    let stressed = member.netlisted.as_option();
    if member.whole.as_option().is_none() && stressed.is_none() {
        return None;
    }
    let mut held = HeldNetlisted {
        read_back: if member.whole.is_set() {
            "show".to_string()
        } else {
            String::new()
        },
        mosfets,
        fingers,
        ..Default::default()
    };
    if let Some(found) = stressed {
        for count in &found.counts {
            match count.name.as_str() {
                "instances" => held.instances = count.count as u32,
                "scaled" => held.scaled = count.count as u32,
                _ => {}
            }
        }
        held.scales = found
            .values
            .iter()
            .filter(|values| values.name == "scale")
            .flat_map(|values| values.values.iter().filter_map(|value| value.value))
            .collect();
    }
    Some(held)
}

/// A simulated member's place: its stage, its session's position among
/// that stage's, its rank, and what its request states of its MOSFETs and
/// fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    stage: u32,
    session: u32,
    rank: u32,
    mosfets: u32,
    fingers: u32,
}

/// The role of the plot of a planned analysis, as its session's output names
/// it.
fn analysis_role(analysis: &compile_rust_proto::ledare::sim::Analysis) -> &'static str {
    use compile_rust_proto::ledare::sim::analysis::Kind;
    match analysis.kind {
        Some(Kind::Op(_)) => "op",
        Some(Kind::Dc(_)) => "dc",
        Some(Kind::Ac(_)) => "ac",
        Some(Kind::Tran(_)) => "tran",
        Some(Kind::Noise(_)) => "noise",
        None => "",
    }
}

/// Holds `bindings`, a simulation's of its session's request `names`, to its
/// deck as the gate's resolver reads it, which names them apart from the
/// compile program: each probe's, net's and net's inside an instance's path
/// a node of the deck, each source's and part's a card of it, and each kept
/// vector one of the request's tables', whose name the resolver reads alike.
fn checked_bindings(at: &str, bindings: &Bindings, names: &SessionNames) -> Result<(), String> {
    let refused = |what: &str, path: &[String], why: String| {
        format!(
            "{at}: its binding of the {what} [{}]: {why}",
            path.join(", ")
        )
    };
    for (what, bound) in [
        ("probe", &bindings.probes),
        ("look's save", &bindings.saves),
        ("net", &bindings.nets),
        ("net inside an instance", &bindings.part_nets),
    ] {
        for found in bound {
            names
                .deck
                .node_at(&found.path)
                .map_err(|why| refused(what, &found.path, why))?;
        }
    }
    for (what, bound) in [("source", &bindings.sources), ("part", &bindings.parts)] {
        for found in bound {
            names
                .deck
                .card_at(&found.path)
                .map_err(|why| refused(what, &found.path, why))?;
        }
    }
    for meter in &bindings.meters {
        for found in &meter.sources {
            names
                .deck
                .card_at(&found.path)
                .map_err(|why| refused("meter", &found.path, why))?;
        }
    }
    for kept in &bindings.kept {
        for vector in &kept.vectors {
            let named = names.tables.iter().any(|table| {
                table
                    .vectors
                    .iter()
                    .any(|named| named.vector.as_option() == Some(vector))
            });
            if !named {
                return Err(refused(
                    "kept vector",
                    &vector.path,
                    format!("no table of its request names its {}", vector.quantity),
                ));
            }
        }
    }
    Ok(())
}

/// Holds what each of `bindings`, a simulation's of its session's request
/// `names`, means, by the name that its fixture `fixture` spells, to the
/// vector or card that the runner and the views read of that name before step
/// 6, as the gate's resolver names it apart of the deck (`Deck::vector`,
/// `Deck::card_paths_of`), so that a binding to another node or card of the
/// deck than its name's fails the gate, whatever comparison follows: of the
/// testbench's own net `N`, `v(N)`; of its voltage source `S`, `i(vS)`; of
/// the probe `P` and a look's save, its node by the fixture's walk
/// (`sim_names::probed`), `v(x<instance>.….<node>)`, or, where a look's
/// meter carries the node up as a port of each subcircuit on its way, the
/// node that the deck's own instances join it to (`Deck::node_vector`); of
/// each node of a reading of a voltage at a terminal or a port, by the
/// reading's walk, alike, and named by the table of every analysis's plot
/// that holds voltages; of a net inside instances `[I…, N]`, `v(x<I>.….N)`;
/// of a part, the card of its names before layout, and after layout the
/// card of an extracted block whose place, or else unit, names the part's
/// schematic device (index.proto, `Bindings.parts`); and of each kept
/// device, of its names, its card, each of whose vectors is its card's or
/// one of its card's pieces, of the kept quantity, and named by the table of
/// every analysis's plot that the simulation reads, `analyses`.
fn meant_bindings(
    at: &str,
    bindings: &Bindings,
    names: &SessionNames,
    simulation: &Simulation,
    fixture: &Fixture,
    (analyses, plotted): (&[&str], &[(&str, &[HeldColumn])]),
) -> Result<(), String> {
    let cells = Cells::default();
    let refused = |what: &str, name: &[String], why: String| {
        format!(
            "{at}: its binding of the {what} [{}]: {why}",
            name.join(", ")
        )
    };
    let meant = |what: &str, bound: &Bound, read: &str, quantity: &str| -> Result<(), String> {
        let resolved = names
            .deck
            .vector(&cells, ResolvedRole::Capture, read)
            .or_else(|first| {
                // A top-level net `onoise…` before a noise analysis is
                // written bare.
                read.strip_prefix("v(")
                    .and_then(|rest| rest.strip_suffix(')'))
                    .filter(|bare| !bare.contains('.'))
                    .map_or(Err(first), |bare| {
                        names.deck.vector(&cells, ResolvedRole::Op, bare)
                    })
            })
            .map_err(|why| refused(what, &bound.name, why))?;
        if resolved.identity.quantity != quantity || resolved.identity.path != bound.path {
            return Err(refused(
                what,
                &bound.name,
                format!(
                    "it is [{}], where the runner before step 6 read {read}, the {} of [{}]",
                    bound.path.join(", "),
                    resolved.identity.quantity,
                    resolved.identity.path.join(", ")
                ),
            ));
        }
        Ok(())
    };
    let one = |what: &str, bound: &Bound| -> Result<String, String> {
        match bound.name.as_slice() {
            [name] => Ok(name.clone()),
            _ => Err(refused(what, &bound.name, "it isn't one name".to_string())),
        }
    };
    let within = |instances: &[String], node: &str| -> String {
        let mut parts: Vec<String> = instances.iter().map(|i| format!("x{i}")).collect();
        parts.push(node.to_string());
        format!("v({})", parts.join("."))
    };
    for bound in &bindings.nets {
        meant(
            "net",
            bound,
            &format!("v({})", one("net", bound)?),
            "voltage",
        )?;
    }
    for bound in &bindings.sources {
        let source = one("source", bound)?.to_ascii_lowercase();
        meant("source", bound, &format!("i(v{source})"), "current")?;
    }
    // A look's saves are bound as its probes are, each its own list.
    for (what, paths, bound) in [
        ("probe", &simulation.probes, &bindings.probes),
        ("look's save", &simulation.saves, &bindings.saves),
    ] {
        if paths.len() != bound.len() {
            return Err(format!(
                "{at}: it has {} of a {what}, bound as {}",
                paths.len(),
                bound.len()
            ));
        }
        for (path, bound) in paths.iter().zip(bound) {
            let testbench = fixture
                .testbench
                .as_option()
                .ok_or_else(|| format!("{at}: its fixture has no testbench"))?;
            let found = sim_names::probed(testbench, path)
                .map_err(|why| refused(what, &bound.name, why))?;
            let instances: Vec<String> = found
                .steps
                .iter()
                .map(|step| step.instance.clone())
                .collect();
            // Of a simulation that meters a look's terminals, a node that a
            // meter carries up to the testbench is the testbench's net of
            // the meter's positive side, which ngspice names as the
            // testbench's (proposals/done/looks.md, step 15): the deck's own
            // connections name it, whatever the binding says.
            let read = names
                .deck
                .node_vector(&instances, &found.node)
                .map_err(|why| refused(what, &bound.name, why))?;
            meant(what, bound, &read, "voltage")?;
        }
    }
    // Its readings of a voltage at a device's terminal or an instance's
    // port (proposals/done/names_and_terminals.md, step 5): each walked by the
    // reading's walk, a terminal by its units and a pin by step 4's record
    // of its points' weights, whichever side of a diode it names, and each
    // node that it reads held as a probe's is, with its weight, a node of the
    // testbench's ground bound to none.
    if simulation.readings.len() != bindings.readings.len() {
        return Err(format!(
            "{at}: it reads {} voltages at terminals or ports, bound as {}",
            simulation.readings.len(),
            bindings.readings.len()
        ));
    }
    for (path, bound) in simulation.readings.iter().zip(&bindings.readings) {
        let what = format!("reading {path:?}");
        // A reading of a terminal that a look's meter meters too reads each
        // occurrence that the meter moves onto a node of its own at that node,
        // the meter's negative side, as the deck's own card of the occurrence
        // joins it (`Deck::terminal_vector`).
        let metered = simulation.meters.contains(path);
        let testbench = fixture
            .testbench
            .as_option()
            .ok_or_else(|| format!("{at}: its fixture has no testbench"))?;
        let walked = sim_compile_reading::reading_with(
            testbench,
            |module| {
                (fixture.annotated.iter())
                    .find(|own| own.module == module)
                    .and_then(sim_compile_reading::Records::of)
            },
            path,
            |_| Ok(None),
        )
        .map_err(|why| format!("{at}: {why}"))?;
        if walked.terms.len() != bound.terms.len() {
            return Err(format!(
                "{at}: its {what} reads {} nodes, bound as {}",
                walked.terms.len(),
                bound.terms.len()
            ));
        }
        for (term, weighted) in walked.terms.iter().zip(&bound.terms) {
            if term.weight.to_bits() != weighted.weight.to_bits() {
                return Err(format!(
                    "{at}: its {what} weighs a node {}, where its walk weighs it {}",
                    weighted.weight, term.weight
                ));
            }
            // What the deck names the node that the term reads, none of the
            // testbench's ground: of an occurrence of a metered terminal, the
            // node that the deck's card of it joins at its terminal, a pin
            // that was on the ground too, which the meter moves onto a node
            // of its own; else the node that its walk reads, as a probe's, a
            // node that a look's meter carries up the testbench's net that the
            // deck's own connections join it to.
            let occurrence = term.occurrence.as_ref().filter(|_| metered);
            let unread = |why: String| match weighted.node.as_option() {
                Some(found) => refused(&what, &found.name, why),
                None => format!("{at}: its {what}: {why}"),
            };
            let expected: Option<String> = match (occurrence, &term.node) {
                (Some(occurrence), _) => {
                    let card = terminal_card(testbench, occurrence).map_err(unread)?;
                    names
                        .deck
                        .terminal_vector(&occurrence.inside, card, occurrence.position)
                        .map_err(unread)?
                }
                (None, None) => None,
                (None, Some(node)) => Some(match node.path() {
                    Some(probe) => {
                        let resolved = sim_names::probed(testbench, &probe).map_err(unread)?;
                        let instances: Vec<String> = resolved
                            .steps
                            .iter()
                            .map(|step| step.instance.clone())
                            .collect();
                        names
                            .deck
                            .node_vector(&instances, &resolved.node)
                            .map_err(unread)?
                    }
                    None => format!("v({})", node.node),
                }),
            };
            match (expected, weighted.node.as_option()) {
                (None, None) => {}
                (Some(read), Some(found)) => {
                    meant(&what, found, &read, "voltage")?;
                    // Its vector is a column of each analysis's stored plot
                    // but a noise analysis's, whose plot holds no node, as
                    // the decoder reads it of each, which refuses a result
                    // whose plot lacks it.
                    for (index, (role, columns)) in plotted.iter().enumerate() {
                        if *role == "noise" {
                            continue;
                        }
                        let held = columns.iter().any(|column| {
                            column.quantity == "voltage" && column.path == found.path
                        });
                        if !held {
                            return Err(refused(
                                &what,
                                &found.name,
                                format!(
                                    "the plot of its analysis {index}, of {role}, has no column \
                                     of its vector, the voltage of [{}]",
                                    found.path.join(", ")
                                ),
                            ));
                        }
                    }
                }
                (None, Some(found)) => {
                    let why = if occurrence.is_some() {
                        "it binds a node where the deck's card of its metered terminal joins it \
                         to the testbench's ground"
                    } else {
                        "it binds a node where its walk reads the testbench's ground"
                    };
                    return Err(refused(&what, &found.name, why.to_string()));
                }
                (Some(read), None) => {
                    let where_read = match (occurrence, &term.node) {
                        (None, Some(node)) => format!(
                            "its walk reads {}",
                            node.path().unwrap_or_else(|| node.node.clone())
                        ),
                        _ => format!("the deck's card of its metered terminal joins it to {read}"),
                    };
                    return Err(format!("{at}: its {what} binds no node where {where_read}"));
                }
            }
        }
    }
    // A look's meters, each source the testbench's own (step 15).
    if simulation.meters.len() != bindings.meters.len() {
        return Err(format!(
            "{at}: it meters {} terminals, bound as {}",
            simulation.meters.len(),
            bindings.meters.len()
        ));
    }
    for meter in &bindings.meters {
        for bound in &meter.sources {
            let source = one("meter", bound)?.to_ascii_lowercase();
            meant("meter", bound, &format!("i(v{source})"), "current")?;
        }
    }
    for bound in &bindings.part_nets {
        let Some((net, instances)) = bound.name.split_last() else {
            return Err(refused(
                "net inside an instance",
                &bound.name,
                "no name".to_string(),
            ));
        };
        meant(
            "net inside an instance",
            bound,
            &within(instances, net),
            "voltage",
        )?;
    }
    for bound in &bindings.parts {
        meant_part(bound, names, fixture).map_err(|why| refused("part", &bound.name, why))?;
    }
    if simulation.kept.len() != bindings.kept.len() {
        return Err(format!(
            "{at}: it keeps {} devices, bound as {}",
            simulation.kept.len(),
            bindings.kept.len()
        ));
    }
    for (kept, vectors) in simulation.kept.iter().zip(&bindings.kept) {
        let cards = names
            .deck
            .card_paths_of(&kept.device)
            .map_err(|why| refused("kept device", &kept.device, why))?;
        for vector in &vectors.vectors {
            let own = cards.iter().any(|card| {
                vector.path.len() >= card.len()
                    && vector.path.len() <= card.len() + 1
                    && vector.path[..card.len()] == card[..]
            });
            if !own || vector.quantity != kept.quantity {
                return Err(refused(
                    "kept device",
                    &kept.device,
                    format!(
                        "its vector, the {} of [{}], isn't a {} of its card's, [{}]",
                        vector.quantity,
                        vector.path.join(", "),
                        kept.quantity,
                        cards
                            .iter()
                            .map(|card| card.join(", "))
                            .collect::<Vec<_>>()
                            .join("] or [")
                    ),
                ));
            }
            for plot in analyses {
                let named = names
                    .plot_tables
                    .get(*plot)
                    .and_then(|&table| names.tables.get(table))
                    .is_some_and(|table| {
                        table
                            .vectors
                            .iter()
                            .any(|named| named.vector.as_option() == Some(vector))
                    });
                if !named {
                    return Err(refused(
                        "kept device",
                        &kept.device,
                        format!(
                            "the table of its plot {plot} doesn't name its vector, the {} of [{}]",
                            vector.quantity,
                            vector.path.join(", ")
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The deck's card of `occurrence`, a terminal's of `testbench`, a fixture's
/// testbench as it is written: an extracted block's card by its name in the
/// module of cards that the occurrence's instances reach, which the deck
/// writes as it is named, and a schematic device by its name, the element
/// whose card the deck names after it (`Deck::card_paths_of`); or why the
/// testbench has no such card.
fn terminal_card<'a>(
    testbench: &'a circuit_rust_proto::ledare::Package,
    occurrence: &'a sim_compile_reading::Occurrence,
) -> Result<TerminalCard<'a>, String> {
    use circuit_rust_proto::ledare::module;
    let index = match &occurrence.unit {
        sim_compile_reading::Unit::Device { name, .. } => return Ok(TerminalCard::Element(name)),
        sim_compile_reading::Unit::Card(index) => *index,
    };
    let modules: HashMap<&str, &circuit_rust_proto::ledare::Module> = (testbench.modules.iter())
        .map(|found| (found.name.as_str(), found))
        .collect();
    let mut module = *modules
        .get(testbench.top.as_str())
        .ok_or_else(|| format!("the testbench has no module {}", testbench.top))?;
    for name in &occurrence.inside {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Err(format!("{} has no instance {name}", module.name));
        };
        let instance = (netlist.instances.iter())
            .find(|found| found.name == *name)
            .ok_or_else(|| format!("{} has no instance {name}", module.name))?;
        module = *modules
            .get(instance.module.as_str())
            .ok_or_else(|| format!("the testbench has no module {}", instance.module))?;
    }
    match &module.body {
        Some(module::Body::Cards(cards)) => cards
            .cards
            .get(index)
            .map(|card| TerminalCard::Named(&card.name))
            .ok_or_else(|| format!("{} has no card {}", module.name, index + 1)),
        _ => Err(format!("{} isn't a module of cards", module.name)),
    }
}

/// Holds a part's binding `bound` to what its names mean, of its session's
/// deck `names` and its fixture `fixture`: before layout, the card of its
/// names, or one of its fingers' cards (`Deck::card_paths_of`); after layout, an extracted block's card, of
/// the instances of its names, whose place names its schematic device, the
/// last place of the card's, or else its first unit, as the views joined an
/// extracted card before step 6.
fn meant_part(bound: &Bound, names: &SessionNames, fixture: &Fixture) -> Result<(), String> {
    if names
        .deck
        .card_paths_of(&bound.name)
        .is_ok_and(|paths| paths.contains(&bound.path))
    {
        return Ok(());
    }
    let (card, module) = names.deck.card_named_at(&bound.path)?;
    let instances = bound.path.len() - 1;
    if bound.name.len() <= instances
        || names.deck.instance_path_of(&bound.name[..instances])? != bound.path[..instances]
    {
        return Err(format!(
            "it is [{}], which is no card of its names, nor inside their instances",
            bound.path.join(", ")
        ));
    }
    let annotated = fixture
        .annotated
        .iter()
        .find(|found| found.module.eq_ignore_ascii_case(&module))
        .ok_or_else(|| {
            format!(
                "it is [{}], which is no card of its names, and {module} carries no places or units",
                bound.path.join(", ")
            )
        })?;
    let places = annotated
        .places
        .as_option()
        .map_or(&[][..], |found| found.places.as_slice());
    let units = annotated
        .units
        .as_option()
        .map_or(&[][..], |found| found.units.as_slice());
    let device = places
        .iter()
        .rev()
        .find(|place| place.instance.eq_ignore_ascii_case(&card))
        .map(|place| place.device.as_str())
        .or_else(|| {
            units
                .iter()
                .find(|unit| unit.instance.eq_ignore_ascii_case(&card))
                .map(|unit| unit.device.as_str())
        })
        .ok_or_else(|| {
            format!(
                "it is [{}], the card {card} of {module}, which no place or unit names",
                bound.path.join(", ")
            )
        })?;
    if bound.name[instances..]
        .iter()
        .map(String::as_str)
        .ne(device.split('.'))
    {
        return Err(format!(
            "it is [{}], the card {card} of {module}, which its place or unit names {device}",
            bound.path.join(", ")
        ));
    }
    Ok(())
}

/// The simulation at `position` of `invocation`, of its file's `analyses`,
/// `located` in `member`, whose session is `placed`, whose files are those of
/// `found`, the session, of the request `names`, and whose bindings are
/// `bindings`. What it reads is what its index points it at: each analysis's
/// plot and noise totals, its capture and its listing, each listed as the
/// read of the place that it reads it as, so that a pointer at another file
/// lists a read whose file's place differs, which `compare-held` refuses;
/// each a plot of the role that its analysis gives, its capture of the
/// capture's and its listing a listing. Its read-backs, which the index
/// points at by its member's records, are its seed's of its rank or shared.
#[allow(clippy::too_many_arguments)]
fn held_simulation(
    invocation: &str,
    position: usize,
    simulation: &Simulation,
    fixture: &Fixture,
    located: &Located,
    member: &Member,
    placed: Placed,
    found: &HeldSession,
    names: &SessionNames,
    bindings: &Bindings,
    pool_tables: &[HeldTable],
) -> Result<HeldSimulation, String> {
    let at = format!("{invocation} simulation {position}");
    let analyses = simulation.analyses.as_slice();
    let outputs = located
        .outputs
        .as_option()
        .ok_or_else(|| format!("{at}: its index gives it no outputs"))?;
    if outputs.analyses.len() != analyses.len() || outputs.noise_totals.len() != analyses.len() {
        return Err(format!(
            "{at}: its index gives it {} analyses' plots and {} noise totals' entries, where it has {} analyses",
            outputs.analyses.len(),
            outputs.noise_totals.len(),
            analyses.len()
        ));
    }
    let slot = |kind: HeldKind, analysis: u32| HeldPlace {
        kind: EnumValue::from(kind),
        seed: located.seed,
        analysis,
        rank: placed.rank,
        ..Default::default()
    };
    let mut reads: Vec<HeldRead> = Vec::new();
    let mut read = |result: &str, place: HeldPlace, role: Option<&str>, what: &str| {
        let name = names.results.get(result).ok_or_else(|| {
            format!("{at}: its index points its {what} at {result:?}, which no output of its session writes")
        })?;
        let file = found
            .files
            .iter()
            .find(|file| &file.name == name)
            .ok_or_else(|| format!("{at}: its session lists no file {name}"))?;
        match (role, &file.content) {
            (Some(role), Some(Content::Plot(plot))) if plot.role == role => {}
            (None, Some(Content::Devices(_))) => {}
            (Some(role), _) => {
                return Err(format!(
                    "{at}: its index points its {what} at {name}, which is no plot of {role:?}"
                ));
            }
            (None, _) => {
                return Err(format!(
                    "{at}: its index points its {what} at {name}, which is no listing"
                ));
            }
        }
        reads.push(HeldRead {
            place: MessageField::some(place),
            file: name.clone(),
            ..Default::default()
        });
        Ok::<(), String>(())
    };
    for (index, analysis) in analyses.iter().enumerate() {
        let role = analysis_role(analysis);
        read(
            &outputs.analyses[index],
            slot(HeldKind::ANALYSIS, index as u32),
            Some(role),
            &format!("analysis {index}'s plot"),
        )?;
        let totals = outputs.noise_totals[index].as_str();
        match (role == "noise", totals.is_empty()) {
            (true, false) => read(
                totals,
                slot(HeldKind::NOISE_TOTALS, index as u32),
                Some("noise_totals"),
                &format!("analysis {index}'s noise totals"),
            )?,
            (false, true) => {}
            (true, true) => {
                return Err(format!(
                    "{at}: its index gives its noise analysis {index} no totals"
                ));
            }
            (false, false) => {
                return Err(format!(
                    "{at}: its index gives its analysis {index}, of {role:?}, the noise totals {totals:?}"
                ));
            }
        }
    }
    read(
        &outputs.capture,
        slot(HeldKind::CAPTURE, 0),
        Some("capture"),
        "capture",
    )?;
    read(
        &outputs.devices,
        slot(HeldKind::DEVICES, 0),
        None,
        "listing",
    )?;
    let mut read_backs: Vec<(&HeldPlace, &str)> = found
        .files
        .iter()
        .filter_map(|file| {
            let place = file.place.as_option()?;
            (kind_of(place) == HeldKind::READ_BACK
                && (place.shared || place.rank == placed.rank)
                && place.seed == located.seed)
                .then_some((place, file.name.as_str()))
        })
        .collect();
    read_backs.sort_by_key(|(place, _)| read_order(place));
    let wanted = if member.whole.as_option().is_none() {
        0
    } else if member.set == MISMATCH && located.seed > 0 {
        2
    } else {
        1
    };
    if read_backs.len() != wanted {
        return Err(format!(
            "{at}: its session gives it {} read-back file(s), where its member reads back {wanted}",
            read_backs.len()
        ));
    }
    reads.extend(read_backs.into_iter().map(|(place, file)| HeldRead {
        place: MessageField::some(place.clone()),
        file: file.to_string(),
        ..Default::default()
    }));
    checked_bindings(&at, bindings, names)?;
    let plots: Vec<&str> = outputs
        .analyses
        .iter()
        .filter_map(|result| names.results.get(result).map(String::as_str))
        .collect();
    // Each analysis's role and its stored plot's columns, which a reading's
    // vectors must be among as the decoder reads them.
    let mut plotted: Vec<(&str, &[HeldColumn])> = Vec::with_capacity(analyses.len());
    for (index, analysis) in analyses.iter().enumerate() {
        let columns = (names.results.get(&outputs.analyses[index]))
            .and_then(|name| found.files.iter().find(|file| &file.name == name))
            .and_then(|file| match &file.content {
                Some(Content::Plot(plot)) => pool_tables.get(plot.table as usize),
                _ => None,
            })
            .ok_or_else(|| format!("{at}: its analysis {index}'s plot has no columns"))?;
        plotted.push((analysis_role(analysis), columns.columns.as_slice()));
    }
    meant_bindings(
        &at,
        bindings,
        names,
        simulation,
        fixture,
        (&plots, &plotted),
    )?;
    read_records(&at, member, located.seed, placed.rank, names)?;
    Ok(HeldSimulation {
        invocation: invocation.to_string(),
        position: position as u32,
        set: member.set.clone(),
        key: member.key.clone(),
        seed: located.seed,
        estimates: located.estimates.clone(),
        added: located.added.clone(),
        session_stage: placed.stage,
        session: placed.session,
        rank: placed.rank,
        reads,
        netlisted: match netlisted(member, placed.mosfets, placed.fingers) {
            Some(found) => MessageField::some(found),
            None => MessageField::default(),
        },
        bindings_sha256: sha256_hex(&bindings.encode_to_vec()),
        ..Default::default()
    })
}

/// Holds the records that a simulation of the member `member`, of the seed
/// `seed` and the rank `rank` in its session of the request `names`, reads
/// back, as the runner reads them (stages.rs, `read_back`): the whole
/// netlist's and its own seed's, by the names that its own member's index
/// entry gives, of whatever stage, each one of the session's records that
/// its producing members name, of the whole netlist's place and of its seed's
/// of its rank or shared; so that a member that a later stage reuses, whose
/// index entry names another record, or none of the session's, fails the
/// gate.
fn read_records(
    at: &str,
    member: &Member,
    seed: u32,
    rank: u32,
    names: &SessionNames,
) -> Result<(), String> {
    let Some(whole) = member.whole.as_option() else {
        return Ok(());
    };
    let own = member
        .records
        .iter()
        .find(|covered| covered.seed == seed)
        .ok_or_else(|| {
            format!(
                "{at}: its member {} names no record of its seed {seed}",
                member.key
            )
        })?;
    for (covered, is_whole) in [(whole, true), (own, false)] {
        let Some((place, whole_place)) = names.records.get(&covered.record) else {
            return Err(format!(
                "{at}: its member {} names the record {:?}, which its session's members don't",
                member.key, covered.record
            ));
        };
        let fits = *whole_place == is_whole
            && (is_whole || (place.seed == seed && (place.shared || place.rank == rank)));
        if !fits {
            return Err(format!(
                "{at}: its member {} names the record {:?} as its {}, which is the session's of seed {}{}",
                member.key,
                covered.record,
                if is_whole {
                    "whole netlist's"
                } else {
                    "seed's"
                },
                place.seed,
                if *whole_place {
                    ", its whole netlist's"
                } else {
                    ""
                }
            ));
        }
    }
    Ok(())
}

/// A session that a stage simulated, as the lister keeps it for the
/// simulations that read it: its position among its stage's, its members'
/// keys, what its request states of its MOSFETs and fingers, and its
/// request's names.
type Listed = (u32, Vec<String>, u32, u32, SessionNames);

/// Where a pool's sessions' results are: each session's directory, by its
/// set and its name.
pub type SessionDirectories = BTreeMap<(String, String), PathBuf>;

/// The message of the file `path`.
fn decoded<M: Message>(path: &Path) -> Result<M, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    build_decode::decode(&bytes).map_err(|e| format!("can't decode {}: {e}", path.display()))
}

/// The held-equal listing of pool `label`, of rule `kind`, of this format:
/// its stages `0..=final_stage` of `pool_dir`, which holds each stage's plan,
/// and of each stage but the last its simulations, index and requests, and
/// its sessions' results in `results`. Each stage's plan is held to its
/// embedded calibration batches as the symmetry readings hold them (#178's
/// check), before anything else of it is read.
pub fn held_pool(
    label: &str,
    kind: PoolKind,
    pool_dir: &Path,
    final_stage: u32,
    results: &SessionDirectories,
) -> Result<HeldPool, String> {
    let mut stages: Vec<HeldStage> = Vec::new();
    let mut tables = PoolTables::default();
    // Each session that a stage simulated, by its stage, its set and its
    // name: its position among its stage's, its members' keys, what its
    // request states of its MOSFETs and fingers, and its request's names.
    let mut listed: HashMap<(u32, String, String), Listed> = HashMap::new();
    // Each member's key, by its set, of the stage that simulated it.
    let mut simulated: HashMap<(String, String), u32> = HashMap::new();
    for stage in 0..=final_stage {
        let at = |e: String| format!("{label} stage_{stage}: {e}");
        let plan: Preparation =
            decode_plan(&pool_dir.join(format!("stage_{stage}_plan.binpb"))).map_err(at)?;
        plan_without_bound_identity(&plan).map_err(at)?;
        let calibration_batches = plan
            .invocations
            .iter()
            .filter_map(|inv| inv.state.as_option())
            .filter(|state| state.type_name == CALIBRATION_STATE)
            .filter(|state| {
                build_decode::decode::<calibration_rust_proto::ledare::CalibrationState>(
                    &state.payload,
                )
                .is_ok_and(|found| found.batch.is_set())
            })
            .count() as u32;
        let planned: Vec<(&str, &[u32])> = plan
            .invocations
            .iter()
            .filter_map(|invocation| {
                let last = invocation.history.last()?;
                (last.stage == stage)
                    .then_some((invocation.id.as_str(), last.simulations.as_slice()))
            })
            .collect();
        if stage == final_stage {
            if !planned.is_empty() {
                return Err(at("the last stage simulates".to_string()));
            }
            stages.push(HeldStage {
                stage: Some(stage),
                calibration_batches,
                ..Default::default()
            });
            continue;
        }
        let compiled: Compiled =
            decoded(&pool_dir.join(format!("compiled_{stage}.binpb"))).map_err(at)?;
        let simulations: StageSimulations =
            decoded(&pool_dir.join(format!("simulations_{stage}.binpb"))).map_err(at)?;
        if compiled.stage != stage || compiled.simulations.len() != simulations.simulations.len() {
            return Err(at(format!(
                "its index, of stage {} and {} simulations, isn't of its {} simulations",
                compiled.stage,
                compiled.simulations.len(),
                simulations.simulations.len()
            )));
        }
        let mut sessions = Vec::new();
        for (index, session) in stage_sessions(&compiled).map_err(at)?.iter().enumerate() {
            let request = pool_dir
                .join(format!("{}_requests_{stage}", session.set))
                .join(format!("{}.binpb", session.name));
            let result = results
                .get(&(session.set.clone(), session.name.clone()))
                .ok_or_else(|| {
                    at(format!(
                        "no result of the {} session {} in the build's outputs",
                        session.set, session.name
                    ))
                })?;
            let members: Vec<&Member> = session
                .indexes
                .iter()
                .map(|&index| &compiled.members[index])
                .collect();
            let (held, mosfets, fingers, names) =
                held_session(session, &members, &request, result, &mut tables).map_err(at)?;
            sessions.push(held);
            for member in &session.members {
                if simulated
                    .insert((session.set.clone(), member.clone()), stage)
                    .is_some()
                {
                    return Err(at(format!("two sessions simulate {member}")));
                }
            }
            listed.insert(
                (stage, session.set.clone(), session.name.clone()),
                (
                    index as u32,
                    session.members.clone(),
                    mosfets,
                    fingers,
                    names,
                ),
            );
        }
        let mut held_simulations = Vec::new();
        for (invocation, positions) in planned {
            for (position, &at_file) in positions.iter().enumerate() {
                let (Some(found), Some(planned)) = (
                    compiled.simulations.get(at_file as usize),
                    simulations.simulations.get(at_file as usize),
                ) else {
                    return Err(at(format!(
                        "{invocation} simulation {position}: no simulation {at_file} of the stage"
                    )));
                };
                let member = compiled.members.get(found.member as usize).ok_or_else(|| {
                    at(format!(
                        "{invocation} simulation {position}: no member {}",
                        found.member
                    ))
                })?;
                // Its member's session, where its member's index entry
                // points: of its stage, its set and its name, holding its key.
                let (session, members, mosfets, fingers, names) = listed
                    .get(&(member.stage, member.set.clone(), member.session.clone()))
                    .ok_or_else(|| {
                        at(format!(
                            "{invocation} simulation {position}: its member {} names the {} session {} of stage {}, which no stage up to this one simulated",
                            member.key, member.set, member.session, member.stage
                        ))
                    })?;
                let rank = members
                    .iter()
                    .position(|key| key == &member.key)
                    .ok_or_else(|| {
                        at(format!(
                            "{invocation} simulation {position}: its member {} isn't one of its session {}'s",
                            member.key, member.session
                        ))
                    })?;
                let placed = Placed {
                    stage: member.stage,
                    session: *session,
                    rank: rank as u32,
                    mosfets: *mosfets,
                    fingers: *fingers,
                };
                let held = if placed.stage == stage {
                    &sessions[placed.session as usize]
                } else {
                    &stages[placed.stage as usize].sessions[placed.session as usize]
                };
                let bindings = compiled.bindings.get(found.bindings as usize).ok_or_else(|| {
                    at(format!(
                        "{invocation} simulation {position}: its index names bindings {}, of {}",
                        found.bindings,
                        compiled.bindings.len()
                    ))
                })?;
                let default_simulation = Simulation::default();
                let simulation = planned
                    .simulation
                    .as_option()
                    .unwrap_or(&default_simulation);
                let fixture = simulations
                    .fixtures
                    .get(planned.fixture as usize)
                    .ok_or_else(|| {
                        at(format!(
                            "{invocation} simulation {position}: no fixture {} of the stage",
                            planned.fixture
                        ))
                    })?;
                held_simulations.push(
                    held_simulation(
                        invocation,
                        position,
                        simulation,
                        fixture,
                        found,
                        member,
                        placed,
                        held,
                        names,
                        bindings,
                        &tables.tables,
                    )
                    .map_err(at)?,
                );
            }
        }
        stages.push(HeldStage {
            stage: Some(stage),
            simulations: held_simulations,
            sessions,
            calibration_batches,
            ..Default::default()
        });
    }
    Ok(HeldPool {
        label: label.to_string(),
        kind: EnumValue::from(kind),
        stages,
        tables: tables.tables,
        devices: tables.devices,
        ..Default::default()
    })
}

/// What `held` reads of its build's events beyond what `list` reads: each
/// pool's sessions' results, of its `default` output group, which holds every
/// stage's results.
#[derive(Debug, Default)]
pub struct HeldBuildEvents {
    pub sessions: BTreeMap<String, SessionDirectories>,
}

/// Reads Bazel's `--build_event_json_file` for `held`: of each pool of
/// `pools` its `default` output group's sessions' results under the solver
/// target's `<set>_results`, each session's directory by the file of its
/// `session.binpb`.
pub fn parse_held_build_events(
    events_path: &Path,
    pools: &[String],
) -> Result<HeldBuildEvents, String> {
    use std::io::BufRead as _;
    let wanted: BTreeSet<&str> = pools.iter().map(|p| crate::normalize_label(p)).collect();
    let file = File::open(events_path)
        .map_err(|e| format!("can't open build events {}: {e}", events_path.display()))?;
    let reader = BufReader::with_capacity(1 << 20, file);
    // Each named set's children, and the files that `held` reads of it, each
    // by its name and its URI.
    type NamedSet = (Vec<String>, Vec<(String, String)>);
    let mut named: HashMap<String, NamedSet> = HashMap::new();
    let mut roots: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (line_no, line) in reader.lines().enumerate() {
        let line =
            line.map_err(|e| format!("can't read build events line {}: {e}", line_no + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        let event: crate::BepEvent = serde_json::from_str(&line)
            .map_err(|e| format!("invalid JSON in build events line {}: {e}", line_no + 1))?;
        let Some(id) = event.id else {
            continue;
        };
        if let Some(set) = id.named_set.and_then(|s| s.id)
            && let Some(files) = event.named_set_of_files
        {
            let children = files.file_sets.into_iter().filter_map(|c| c.id).collect();
            let kept = files
                .files
                .into_iter()
                .filter_map(|f| Some((f.name?, f.uri?)))
                .filter(|(name, _)| {
                    name.starts_with(crate::SOLVER_OUTPUT_PREFIX)
                        && name.ends_with("/session.binpb")
                })
                .collect();
            named.insert(set, (children, kept));
        }
        if let Some(completed) = id.target_completed
            && completed.aspect.as_deref().unwrap_or("").is_empty()
            && let Some(label) = completed.label
        {
            let label = crate::normalize_label(&label).to_string();
            if !wanted.contains(label.as_str()) {
                continue;
            }
            let mut sets = Vec::new();
            if let Some(done) = event.completed {
                if !done.success {
                    return Err(format!("{label}: did not build successfully"));
                }
                for group in done.output_group {
                    if group.name.as_deref() == Some("default") {
                        sets.extend(group.file_sets.into_iter().filter_map(|r| r.id));
                    }
                }
            }
            roots.insert(label, sets);
        }
    }
    let files_of = |label: &str| -> Result<Vec<(String, String)>, String> {
        let Some(sets) = roots.get(label) else {
            return Err(format!("{label}: no completion event in build events"));
        };
        let mut pending: Vec<&str> = sets.iter().map(String::as_str).collect();
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut found = Vec::new();
        while let Some(set) = pending.pop() {
            if !visited.insert(set) {
                continue;
            }
            let (children, files) = named
                .get(set)
                .ok_or_else(|| format!("{label}: missing namedSetOfFiles {set:?}"))?;
            pending.extend(children.iter().map(String::as_str));
            found.extend(files.iter().cloned());
        }
        Ok(found)
    };
    let local = |name: &str, uri: &str| -> Result<PathBuf, String> {
        crate::file_uri_to_path(uri)
            .ok_or_else(|| format!("{name} is not a local file output (uri: {uri})"))
    };
    let mut found = HeldBuildEvents::default();
    for pool in &wanted {
        let mut sessions = SessionDirectories::new();
        for (name, uri) in files_of(pool)? {
            let Some(rest) = name.strip_prefix(crate::SOLVER_OUTPUT_PREFIX) else {
                continue;
            };
            let Some((kind, child)) = rest.split_once('/') else {
                continue;
            };
            let Some(set) = kind.strip_suffix("_results") else {
                continue;
            };
            let Some(session) = child.strip_suffix("/session.binpb") else {
                continue;
            };
            let path = local(&name, &uri)?;
            let directory = path
                .parent()
                .ok_or_else(|| format!("{name}: no directory"))?
                .to_path_buf();
            if let Some(other) =
                sessions.insert((set.to_string(), session.to_string()), directory.clone())
                && other != directory
            {
                return Err(format!(
                    "{pool}: the {set} session {session} is in two directories, {} and {}",
                    other.display(),
                    directory.display()
                ));
            }
        }
        found.sessions.insert((*pool).to_string(), sessions);
    }
    Ok(found)
}

/// Appends `value` as a protobuf varint to `out`.
fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Writes a listing one pool at a time: its format, then each pool as a
/// `pools` entry, as the listing's encoding is. It writes `<path>.partial`
/// and renames it to `path` once it has finished, so that a listing cut
/// short by a failure is never taken for a whole one.
pub struct HeldWriter {
    output: BufWriter<File>,
    partial: PathBuf,
    path: PathBuf,
    written: u64,
}

impl HeldWriter {
    /// A listing of `format` at `path`.
    pub fn create(path: &Path, format: u32) -> Result<HeldWriter, String> {
        let mut partial = path.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        let file = File::create(&partial)
            .map_err(|e| format!("can't write {}: {e}", partial.display()))?;
        let mut writer = HeldWriter {
            output: BufWriter::new(file),
            partial,
            path: path.to_path_buf(),
            written: 0,
        };
        let mut head = Vec::new();
        varint(1 << 3, &mut head);
        varint(u64::from(format), &mut head);
        writer.write(&head)?;
        Ok(writer)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.written += bytes.len() as u64;
        self.output
            .write_all(bytes)
            .map_err(|e| format!("can't write {}: {e}", self.partial.display()))
    }

    /// Appends `pool`.
    pub fn pool(&mut self, pool: &HeldPool) -> Result<(), String> {
        let body = pool.encode_to_vec();
        let mut head = Vec::new();
        varint((2 << 3) | 2, &mut head);
        varint(body.len() as u64, &mut head);
        self.write(&head)?;
        self.write(&body)
    }

    /// Flushes the listing and names it `path`, and gives its length in
    /// bytes.
    pub fn finish(mut self) -> Result<u64, String> {
        self.output
            .flush()
            .map_err(|e| format!("can't write {}: {e}", self.partial.display()))?;
        std::fs::rename(&self.partial, &self.path).map_err(|e| {
            format!(
                "can't rename {} to {}: {e}",
                self.partial.display(),
                self.path.display()
            )
        })?;
        Ok(self.written)
    }
}

/// Reads a listing one pool at a time, as `HeldWriter` writes it: its
/// format first and once, then its pools, each no longer than what is left
/// of the listing, decoded without an unknown field anywhere in it, labelled,
/// and in their labels' order. A listing that is anything else is refused.
pub struct HeldReader<R: Read> {
    input: R,
    what: String,
    left: u64,
    format: Option<u32>,
    pools: usize,
    last: Option<String>,
}

/// A varint of `input`, of which `left` bytes are left; none at its end,
/// before any byte.
fn read_varint<R: Read>(input: &mut R, left: &mut u64, what: &str) -> Result<Option<u64>, String> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let mut byte = [0u8; 1];
        match input.read(&mut byte) {
            Ok(0) if shift == 0 => return Ok(None),
            Ok(0) => return Err(format!("{what}: cut short within a varint")),
            Ok(_) => *left = left.saturating_sub(1),
            Err(e) => return Err(format!("{what}: {e}")),
        }
        // The tenth byte holds the 64th bit alone: any other is a value
        // past 64 bits, or a varint longer than ten bytes.
        if shift == 63 && byte[0] > 1 {
            return Err(format!("{what}: a varint past 64 bits"));
        }
        value |= u64::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            return Ok(Some(value));
        }
    }
    unreachable!("the tenth byte ends a varint or is refused")
}

/// How many unknown fields `pool` holds, in any message of it.
pub fn held_unknown_fields(pool: &HeldPool) -> usize {
    let place =
        |place: Option<&HeldPlace>| place.map_or(0, |found| found.__buffa_unknown_fields.len());
    let mut count = pool.__buffa_unknown_fields.len();
    for table in &pool.tables {
        count += table.__buffa_unknown_fields.len();
        count += table
            .columns
            .iter()
            .map(|c| c.__buffa_unknown_fields.len())
            .sum::<usize>();
    }
    count += pool
        .devices
        .iter()
        .map(|d| d.__buffa_unknown_fields.len())
        .sum::<usize>();
    for stage in &pool.stages {
        count += stage.__buffa_unknown_fields.len();
        for sim in &stage.simulations {
            count += sim.__buffa_unknown_fields.len();
            if let Some(found) = sim.netlisted.as_option() {
                count += found.__buffa_unknown_fields.len();
            }
            for read in &sim.reads {
                count += read.__buffa_unknown_fields.len() + place(read.place.as_option());
            }
        }
        for session in &stage.sessions {
            count += session.__buffa_unknown_fields.len();
            count += session
                .seeds
                .iter()
                .map(|s| s.__buffa_unknown_fields.len())
                .sum::<usize>();
            for record in &session.records {
                count += record.__buffa_unknown_fields.len() + place(record.place.as_option());
                count += record
                    .counts
                    .iter()
                    .map(|c| c.__buffa_unknown_fields.len())
                    .sum::<usize>();
            }
            for file in &session.files {
                count += file.__buffa_unknown_fields.len() + place(file.place.as_option());
                count += match &file.content {
                    Some(Content::Plot(plot)) => plot.__buffa_unknown_fields.len(),
                    Some(Content::Devices(devices)) => devices.__buffa_unknown_fields.len(),
                    Some(Content::ReadBack(read)) => read.__buffa_unknown_fields.len(),
                    None => 0,
                };
            }
        }
    }
    count
}

impl HeldReader<BufReader<File>> {
    /// The listing at `path`.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        let length = file
            .metadata()
            .map_err(|e| format!("can't read {}: {e}", path.display()))?
            .len();
        Ok(HeldReader::new(
            BufReader::with_capacity(1 << 20, file),
            length,
            &path.display().to_string(),
        ))
    }
}

impl<R: Read> HeldReader<R> {
    /// The listing of `length` bytes that `input` reads, named `what` in
    /// refusals.
    pub fn new(input: R, length: u64, what: &str) -> Self {
        HeldReader {
            input,
            what: what.to_string(),
            left: length,
            format: None,
            pools: 0,
            last: None,
        }
    }

    /// The listing's next pool, none at its end; its format is read on the
    /// way.
    pub fn next_pool(&mut self) -> Result<Option<HeldPool>, String> {
        loop {
            let Some(key) = read_varint(&mut self.input, &mut self.left, &self.what)? else {
                if self.format.is_none() {
                    return Err(format!("{}: no format", self.what));
                }
                return Ok(None);
            };
            match key {
                0x08 => {
                    if self.format.is_some() || self.pools > 0 {
                        return Err(format!(
                            "{}: a format after its format or its pools",
                            self.what
                        ));
                    }
                    let format = read_varint(&mut self.input, &mut self.left, &self.what)?
                        .ok_or_else(|| format!("{}: cut short in its format", self.what))?;
                    let format = u32::try_from(format)
                        .map_err(|_| format!("{}: a format of {format}", self.what))?;
                    self.format = Some(format);
                }
                0x12 => {
                    if self.format.is_none() {
                        return Err(format!("{}: a pool before its format", self.what));
                    }
                    let length = read_varint(&mut self.input, &mut self.left, &self.what)?
                        .ok_or_else(|| format!("{}: cut short in a pool", self.what))?;
                    if length > self.left {
                        return Err(format!(
                            "{}: a pool of {length} bytes, where {} are left",
                            self.what, self.left
                        ));
                    }
                    let mut body = vec![0u8; length as usize];
                    self.input
                        .read_exact(&mut body)
                        .map_err(|e| format!("{}: a pool cut short: {e}", self.what))?;
                    self.left -= length;
                    let pool: HeldPool = build_decode::decode(&body)
                        .map_err(|e| format!("{}: can't decode a pool: {e}", self.what))?;
                    if pool.label.is_empty() {
                        return Err(format!("{}: a pool without a label", self.what));
                    }
                    let unknown = held_unknown_fields(&pool);
                    if unknown > 0 {
                        return Err(format!(
                            "{}: {} has {unknown} unknown field(s)",
                            self.what, pool.label
                        ));
                    }
                    if self.last.as_ref().is_some_and(|last| *last >= pool.label) {
                        return Err(format!(
                            "{}: {} out of its labels' order",
                            self.what, pool.label
                        ));
                    }
                    self.last = Some(pool.label.clone());
                    self.pools += 1;
                    return Ok(Some(pool));
                }
                other => {
                    return Err(format!(
                        "{}: field {} of wire type {}, which a held listing hasn't",
                        self.what,
                        other >> 3,
                        other & 7
                    ));
                }
            }
        }
    }

    /// The listing's format, once read.
    pub fn format(&self) -> Option<u32> {
        self.format
    }
}
