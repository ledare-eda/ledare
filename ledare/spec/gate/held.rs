// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The held-equal listing (held.proto): what step 6 of
//! proposals/pdk_packages.md holds equal of the pools across a change of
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
//! the identity that its request's table gives the label that names it.
//!
//! The listing of the format before (format 1), of each stage's merged plan,
//! its requests and its results, whose columns the gate's own resolver named
//! (resolve.rs), was written by this lister's version of that commit.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{
    HeldColumn, HeldCount, HeldDevice, HeldDevices, HeldFile, HeldKind, HeldNetlisted, HeldPlace,
    HeldPlot, HeldPool, HeldRead, HeldRecord, HeldSeeds, HeldSession, HeldSimulation, HeldStage,
    HeldTable, PoolKind,
};
use index_rust_proto::ledare::sim::{Compiled, Located, Member};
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
) -> Result<Vec<HeldRecord>, String> {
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
    for whole in wholes {
        held.push(held_record(
            records,
            whole,
            place(0, several, 0),
            true,
            &session.name,
        )?);
    }
    for ((shared, rank, seed), name) in seeded {
        held.push(held_record(
            records,
            name,
            place(seed, shared, rank),
            false,
            &session.name,
        )?);
    }
    Ok(held)
}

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
) -> Result<(HeldSession, u32, u32), String> {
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
            records: held_records(session, members, &records)?,
            ..Default::default()
        },
        mosfets,
        fingers,
    ))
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

/// The simulation at `position` of `invocation`, of its file's `analyses`
/// and noise analyses, `located` in `member`, whose session is `placed`, and
/// whose files are those of `found`, the session.
fn held_simulation(
    invocation: &str,
    position: usize,
    analyses: (usize, usize),
    located: &Located,
    member: &Member,
    placed: Placed,
    found: &HeldSession,
) -> Result<HeldSimulation, String> {
    let mut reads: Vec<(&HeldPlace, &str)> = found
        .files
        .iter()
        .filter_map(|file| {
            let place = file.place.as_option()?;
            ((place.shared || place.rank == placed.rank) && place.seed == located.seed)
                .then_some((place, file.name.as_str()))
        })
        .collect();
    reads.sort_by_key(|(place, _)| read_order(place));
    let count = |kind: HeldKind| reads.iter().filter(|(p, _)| kind_of(p) == kind).count();
    let read_backs = if member.whole.as_option().is_none() {
        0
    } else if member.set == MISMATCH && located.seed > 0 {
        2
    } else {
        1
    };
    let expected = [
        (HeldKind::ANALYSIS, analyses.0),
        (HeldKind::NOISE_TOTALS, analyses.1),
        (HeldKind::CAPTURE, 1),
        (HeldKind::DEVICES, 1),
        (HeldKind::READ_BACK, read_backs),
    ];
    for (kind, wanted) in expected {
        if count(kind) != wanted {
            return Err(format!(
                "{invocation} simulation {position}: its session gives it {} file(s) of kind {kind:?}, where its simulation gives {wanted}",
                count(kind)
            ));
        }
    }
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
        reads: reads
            .into_iter()
            .map(|(place, file)| HeldRead {
                place: MessageField::some(place.clone()),
                file: file.to_string(),
                ..Default::default()
            })
            .collect(),
        netlisted: match netlisted(member, placed.mosfets, placed.fingers) {
            Some(found) => MessageField::some(found),
            None => MessageField::default(),
        },
        ..Default::default()
    })
}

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
    // Each member's session, by its set and key.
    let mut located: HashMap<(String, String), Placed> = HashMap::new();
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
            let (held, mosfets, fingers) =
                held_session(session, &members, &request, result, &mut tables).map_err(at)?;
            sessions.push(held);
            for (rank, member) in session.members.iter().enumerate() {
                let key = (session.set.clone(), member.clone());
                let placed = Placed {
                    stage,
                    session: index as u32,
                    rank: rank as u32,
                    mosfets,
                    fingers,
                };
                if located.insert(key, placed).is_some() {
                    return Err(at(format!("two sessions simulate {member}")));
                }
            }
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
                let &placed = located
                    .get(&(member.set.clone(), member.key.clone()))
                    .ok_or_else(|| {
                        at(format!(
                            "{invocation} simulation {position}: no session of the stage or an earlier one simulates {}",
                            member.key
                        ))
                    })?;
                let held = if placed.stage == stage {
                    &sessions[placed.session as usize]
                } else {
                    &stages[placed.stage as usize].sessions[placed.session as usize]
                };
                let analyses = planned.simulation.as_option().map_or((0, 0), |simulation| {
                    let noise = simulation
                        .analyses
                        .iter()
                        .filter(|analysis| {
                            matches!(
                                analysis.kind,
                                Some(compile_rust_proto::ledare::sim::analysis::Kind::Noise(_))
                            )
                        })
                        .count();
                    (simulation.analyses.len(), noise)
                });
                held_simulations.push(
                    held_simulation(invocation, position, analyses, found, member, placed, held)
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
