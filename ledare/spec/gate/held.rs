// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The held-equal listing (held.proto): what step 6 of
//! proposals/pdk_packages.md holds equal of the pools across a change of
//! their results' format, listed of today's format (`held_pool`) and compared
//! by place (`compare_held`) (docs/internal/simulations.md, "The held-equal
//! listing").
//!
//! Of today's format, a pool's stage is its merged plan, `stage_<n>.binpb`,
//! which holds its planner's plan whole, its invocations sorted by their ids,
//! and the sessions of the stage, those of the requests that it saw first
//! (`seen_requests` and `seen_mismatch_requests`), several of which share a
//! session where `combined` says so; each session's request in
//! `requests_<n>` or `mismatch_requests_<n>`; and each session's result, a
//! directory of its `session.binpb` and its plots' Arrow files, which the
//! build gives. The lister reads them all, and of each plot gives each column
//! its identity by the gate's resolver (resolve.rs), of the session's deck.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use cell_devices_rust_proto::ledare::CellDevices;
use estimate_part_rust_proto::ledare::EstimatePart;
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{
    HeldColumn, HeldCount, HeldDevice, HeldDevices, HeldFile, HeldKind, HeldNetlisted, HeldPlace,
    HeldPlot, HeldPool, HeldRead, HeldReadBack, HeldRecord, HeldSeeds, HeldSession, HeldSimulation,
    HeldStage, HeldTable, PoolKind,
};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, PreparedSession};
use session_buffa_proto::ledare::sim::{SessionRequest, SessionResult};
use sha2::{Digest, Sha256};
use waveforms_read::{Series, Waveforms};

use crate::{
    CALIBRATION_STATE, decode_plan, plan_without_bound_identity, sha256_hex, stage_request_names,
};
use pool_gate_resolve::{Cells, Deck, Identity, Resolved, Role, unit};
use spec_runner::readback::{self, Coefficients};

/// The format of the results that a listing of today's pools lists.
pub const HELD_FORMAT: u32 = 1;

/// The set of the PDK's own models, and of the copy that deals each device's
/// mismatch (`PreparedSession.mismatch_models`).
pub const ORDINARY: &str = "ordinary";
pub const MISMATCH: &str = "mismatch";

/// The set of a session of `mismatch` models.
fn set_of(mismatch: bool) -> &'static str {
    if mismatch { MISMATCH } else { ORDINARY }
}

/// The target whose files are the PDKs' facts that the gate reads: each
/// PDK's descriptor, of its cells' classes, its cell devices, and its stress
/// estimate's coefficients, where it has one.
pub const PDK_FACTS: &str = "//ledare/spec/gate:pdk_facts";

/// Bazel `--remote_download_regex` of `held`: what `list` downloads, every
/// session's result of the solver target, and the PDKs' facts.
pub const HELD_DOWNLOAD_REGEX: &str = r".*/(stage_[0-9]+\.binpb|(mismatch_)?requests_[0-9]+(/.*)?)$|.*/ledare/sim/sessions/solve/(mismatch_)?results/.*|.*/pdks/[^/]+/[^/]+\.binpb";

/// What the gate reads of the PDKs: the cells that the resolver knows, and
/// the coefficients of the stress estimates, by the cells that they shift,
/// which read-backs are held to.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub cells: Cells,
    pub coefficients: BTreeMap<String, Coefficients>,
}

/// The PDKs' facts of `files`: of each `<pdk>_cell_devices.binpb`, a
/// `ledare.CellDevices`, the devices of each cell; of each
/// `<...>_coefficients.binpb`, a stress estimate's `ledare.EstimatePart`, the
/// coefficients of each cell that it shifts, by the descriptor of its own
/// PDK's directory, as `estimates::stress_cells` reads them; and of each
/// other file, a descriptor (`ledare.Pdk`), each cell's class.
pub fn load_facts(files: &[PathBuf]) -> Result<Facts, String> {
    let mut facts = Facts::default();
    let mut devices = 0usize;
    let mut descriptors: BTreeMap<PathBuf, Pdk> = BTreeMap::new();
    let mut parts: Vec<(&PathBuf, EstimatePart)> = Vec::new();
    for path in files {
        let bytes =
            std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let refused = |e: buffa::DecodeError| format!("can't decode {}: {e}", path.display());
        if name.ends_with("_cell_devices.binpb") {
            let found: CellDevices = build_decode::decode(&bytes).map_err(refused)?;
            for cell in &found.cells {
                facts.cells.add_devices(&cell.cell, &cell.devices)?;
            }
            devices += 1;
        } else if name.ends_with("_coefficients.binpb") {
            parts.push((path, build_decode::decode(&bytes).map_err(refused)?));
        } else {
            let pdk: Pdk = build_decode::decode(&bytes).map_err(refused)?;
            for class in &pdk.device_classes {
                for cell in [&class.nmos, &class.pmos] {
                    if let Some(cell) = cell.as_option() {
                        facts.cells.add_class(&cell.cell, "mosfet")?;
                    }
                }
            }
            for class in &pdk.resistor_classes {
                facts.cells.add_class(&class.cell, "resistor")?;
            }
            for class in &pdk.capacitor_classes {
                facts.cells.add_class(&class.cell, "capacitor")?;
                facts.cells.add_class(&class.extracted_cell, "capacitor")?;
            }
            for class in &pdk.diode_classes {
                facts.cells.add_class(&class.cell, "diode")?;
            }
            let directory = path.parent().map(Path::to_path_buf).unwrap_or_default();
            descriptors.insert(directory, pdk);
        }
    }
    if devices == 0 || descriptors.is_empty() {
        return Err(format!(
            "{PDK_FACTS} gave {devices} file(s) of cell devices and {} descriptor(s), where it gives each PDK's",
            descriptors.len()
        ));
    }
    for (path, part) in parts {
        let directory = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let Some(pdk) = descriptors.get(&directory) else {
            return Err(format!(
                "{}: no descriptor of its PDK beside it",
                path.display()
            ));
        };
        let found = estimates::stress_cells(pdk, &estimates::stresses(std::slice::from_ref(&part)))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        for (cell, _, c) in found {
            let coefficients = Coefficients {
                kvth0: c.kvth0,
                ku0: c.ku0,
                wkvth0: c.wkvth0,
                wku0: c.wku0,
                reference: c.reference,
            };
            if facts
                .coefficients
                .insert(cell.clone(), coefficients)
                .is_some_and(|known| known != coefficients)
            {
                return Err(format!("two stress estimates shift the cell {cell} apart"));
            }
        }
    }
    Ok(facts)
}

/// A session that a stage simulated, as its merged plan names it: its set,
/// its request's digest, its members' digests in order, and the outputs that
/// its members share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageSession {
    pub mismatch: bool,
    pub digest: String,
    pub members: Vec<String>,
    pub shared: BTreeSet<String>,
}

/// The sessions that the stage of merged plan `current` simulated, after the
/// stage of `previous`: of each set, `ordinary` and then `mismatch`, its
/// sessions of several of `combined` that the stage added, and a session of
/// each other request that it saw first, in the order of their members, as
/// the merge orders them (`sessions` in ledare/toolbox/ngspice/merge).
pub fn stage_sessions(
    previous: Option<&Preparation>,
    current: &Preparation,
) -> Result<Vec<StageSession>, String> {
    stage_request_names(previous, current)?;
    let earlier = previous.map_or(0, |p| p.combined.len());
    let mut found = Vec::new();
    for mismatch in [false, true] {
        let seen = |plan: &Preparation| -> BTreeSet<String> {
            if mismatch {
                plan.seen_mismatch_requests.iter().cloned().collect()
            } else {
                plan.seen_requests.iter().cloned().collect()
            }
        };
        let before = previous.map(&seen).unwrap_or_default();
        let fresh: BTreeSet<String> = seen(current).difference(&before).cloned().collect();
        let mut sessions: Vec<StageSession> = Vec::new();
        let mut covered: BTreeSet<&str> = BTreeSet::new();
        for combined in &current.combined[earlier..] {
            if combined.mismatch_models != mismatch {
                continue;
            }
            covered.extend(combined.members.iter().map(String::as_str));
            sessions.push(StageSession {
                mismatch,
                digest: combined.digest.clone(),
                members: combined.members.clone(),
                shared: combined.shared_outputs.iter().cloned().collect(),
            });
        }
        for digest in &fresh {
            if !covered.contains(digest.as_str()) {
                sessions.push(StageSession {
                    mismatch,
                    digest: digest.clone(),
                    members: vec![digest.clone()],
                    shared: BTreeSet::new(),
                });
            }
        }
        sessions.sort_by(|a, b| a.members.cmp(&b.members));
        found.extend(sessions);
    }
    Ok(found)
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

/// Where the output `name` of `session` is in it: of a session of several, a
/// member's own by the prefix `m<rank>_`, or one that its members share, as
/// the merge names them; then what it is by its name, as the deck compiler
/// names it: `<seed>_<k>.raw`, `<seed>_<k>_noise.raw`, `<seed>_op.raw`,
/// `<seed>_devices.show`, or `stress_<seed>.show` and `stress_<seed>n.show`.
pub fn place_of(name: &str, session: &StageSession) -> Result<HeldPlace, String> {
    let refused = || {
        format!(
            "session {}: no output that the gate reads: {name:?}",
            session.digest
        )
    };
    let (rank, shared, own) = if session.members.len() > 1 {
        if session.shared.contains(name) {
            (0, true, name)
        } else {
            let (prefix, rest) = name
                .strip_prefix('m')
                .and_then(|rest| rest.split_once('_'))
                .ok_or_else(refused)?;
            let rank = number(prefix)
                .filter(|&rank| (rank as usize) < session.members.len())
                .ok_or_else(refused)?;
            (rank, false, rest)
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

/// Each name's identity in a session's plots, by their roles, which the
/// resolver gives once of the session's deck.
type Resolutions = HashMap<(Role, String), Resolved>;

/// The plot of `path`, a session's file at `place`, with each column's
/// identity of `deck`, its table among its pool's `tables`.
fn held_plot(
    path: &Path,
    place: &HeldPlace,
    deck: &Deck,
    cells: &Cells,
    resolved: &mut Resolutions,
    tables: &mut PoolTables,
) -> Result<HeldPlot, String> {
    // SAFETY: a Bazel output, which no build modifies while `held` reads it:
    // `held` reads after its build, and its users run no other build in its
    // output base meanwhile (docs/internal/simulations.md).
    let plot = unsafe { Waveforms::open(path) }.map_err(|e| format!("{}: {e}", path.display()))?;
    let name = plot.plot().to_string();
    let lower = name.to_lowercase();
    let role = match kind_of(place) {
        HeldKind::CAPTURE if lower.starts_with("operating point") => Role::Capture,
        HeldKind::NOISE_TOTALS if lower == "integrated noise" => Role::NoiseTotals,
        HeldKind::ANALYSIS => Role::of_analysis(&name)
            .ok_or_else(|| format!("{}: no analysis's plot: {name:?}", path.display()))?,
        _ => {
            return Err(format!(
                "{}: its plot {name:?} isn't its output's",
                path.display()
            ));
        }
    };
    for column in plot.columns() {
        if let std::collections::hash_map::Entry::Vacant(entry) =
            resolved.entry((role, column.name.clone()))
        {
            entry.insert(
                deck.vector(cells, role, &column.name)
                    .map_err(|e| format!("{}: {e}", path.display()))?,
            );
        }
    }
    // No two of ngspice's names in a plot are one vector; one name that the
    // plot repeats is one vector twice.
    let mut names: HashMap<&Identity, &str> = HashMap::new();
    for column in plot.columns() {
        let found = &resolved[&(role, column.name.clone())];
        if let Some(other) = names.insert(&found.identity, &column.name)
            && other != column.name
        {
            return Err(format!(
                "{}: {other} and {} are one vector, {} of [{}]",
                path.display(),
                column.name,
                found.identity.quantity,
                found.identity.path.join(", ")
            ));
        }
    }
    let columns = plot
        .columns()
        .iter()
        .map(|column| {
            let found = &resolved[&(role, column.name.clone())];
            HeldColumn {
                quantity: found.identity.quantity.clone(),
                path: found.identity.path.clone(),
                kind: found.kind.to_string(),
                unit: unit(found.kind).to_string(),
                part: column
                    .part
                    .map(|part| part.as_str().to_string())
                    .unwrap_or_default(),
                written: column.name.clone(),
                written_kind: column.kind.clone(),
                ..Default::default()
            }
        })
        .collect();
    let table = tables.table(HeldTable {
        role: role.as_str().to_string(),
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
        role: role.as_str().to_string(),
        table,
        points: plot.points() as u64,
        values,
        ..Default::default()
    })
}

/// The listing of a captured operating point's devices, `text`, each device
/// by the card that holds it, of `deck`, among its pool's `tables`.
fn held_devices(
    text: &str,
    deck: &Deck,
    cells: &Cells,
    tables: &mut PoolTables,
) -> Result<HeldDevices, String> {
    let found = match op_point::devices(text).map_err(|e| e.0)? {
        op_point::Captured::NoOperatingPoint => {
            return Ok(HeldDevices::default());
        }
        op_point::Captured::Values(found) => found,
    };
    let mut held = HeldDevices {
        solved: true,
        ..Default::default()
    };
    for device in found {
        let card = deck.device(cells, &device.name)?;
        let mut hasher = Sha256::new();
        for (_, value) in &device.values {
            match value {
                Some(value) => {
                    hasher.update([1u8]);
                    hasher.update(value.to_le_bytes());
                }
                None => hasher.update([0u8]),
            }
        }
        held.values.push(hasher.finalize().to_vec());
        held.devices.push(tables.device(HeldDevice {
            card: card.card,
            piece: card.piece,
            device_class: card.device_class.to_string(),
            kind: device.kind,
            model: device.model.unwrap_or_default(),
            written: device.name,
            quantities: device.values.into_iter().map(|(name, _)| name).collect(),
            ..Default::default()
        }));
    }
    Ok(held)
}

/// A read-back's file, `text`, named `name`, as the runner's `shown` reads
/// it.
fn held_read_back(text: &str, name: &str) -> HeldReadBack {
    let instances = match spec_runner::readback::shown(text, name) {
        Ok(instances) => instances,
        Err(words) => {
            return HeldReadBack {
                unread: words,
                ..Default::default()
            };
        }
    };
    let mut hasher = Sha256::new();
    let mut bsim4 = 0u64;
    let mut fingers = 0u64;
    for instance in &instances {
        for word in [&instance.name, &instance.device, &instance.model] {
            hasher.update(word.as_bytes());
            hasher.update(b"\n");
        }
        for value in [
            instance.w,
            instance.l,
            instance.sa,
            instance.sb,
            instance.nf,
            instance.delvto,
            instance.mulu0,
        ] {
            hasher.update(value.to_le_bytes());
        }
        if instance.device.starts_with("BSIM4") {
            bsim4 += 1;
            if instance.sa > 0.0 && instance.sb > 0.0 && instance.nf == 1.0 {
                fingers += 1;
            }
        }
    }
    HeldReadBack {
        instances: instances.len() as u64,
        bsim4,
        fingers,
        instances_sha256: hasher.finalize().to_vec(),
        ..Default::default()
    }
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

/// What a member's netlist states of its read-backs, of its simulations'
/// plan: the source that its deck reads back by, whether a sample's
/// read-backs read its circuit with every dealt value negated too (its
/// models deal mismatch, `check_read_back`'s `negated`), the scales of the
/// stress estimate that its modules carry, each distinct one once, in
/// order, as the runner's `check` reads them, and its MOSFET instances and
/// the fingers that the estimate applies to.
#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    pub read_back: String,
    pub negated: bool,
    pub scales: Vec<f64>,
    pub mosfets: u32,
    pub fingers: u32,
}

/// The members' `Expected`, by their sets and keys.
pub type Expectations = HashMap<(bool, String), Expected>;

/// Each count of `found`, in their names' order.
fn counts(found: &readback::Checked) -> Vec<HeldCount> {
    [("fingers", found.fingers), ("instances", found.instances)]
        .into_iter()
        .map(|(name, count)| HeldCount {
            name: name.to_string(),
            count: count as u64,
            ..Default::default()
        })
        .collect()
}

/// The records of `session`'s read-backs, of the texts `read`, by their
/// places (whether shared, rank, seed, and whether of the negated circuit):
/// its whole netlist's, then each seed's, held to its members' netlist,
/// `expected`, by `coefficients`, as the runner's `check` holds them. Refused:
/// members that state their netlists apart, a read-back of a member whose
/// deck reads nothing back, a seed that lacks one of its read-backs, or a
/// read-back of no seed's record.
fn held_records(
    session: &StageSession,
    read: &BTreeMap<(bool, u32, u32, bool), &str>,
    expected: &Expectations,
    coefficients: &BTreeMap<String, Coefficients>,
) -> Result<Vec<HeldRecord>, String> {
    let mut stated: Option<&Expected> = None;
    for member in &session.members {
        let Some(found) = expected.get(&(session.mismatch, member.clone())) else {
            return Err(format!(
                "session {}: no simulation of its stage states the netlist of its member {member}",
                session.digest
            ));
        };
        match stated {
            Some(first) if first != found => {
                return Err(format!(
                    "session {}: its members state their netlists' stress apart",
                    session.digest
                ));
            }
            _ => stated = Some(found),
        }
    }
    let Some(stated) = stated.filter(|found| !found.read_back.is_empty()) else {
        if let Some(((_, _, seed, _), _)) = read.iter().next() {
            return Err(format!(
                "session {}: a read-back of seed {seed}, where its deck reads nothing back",
                session.digest
            ));
        }
        return Ok(Vec::new());
    };
    if stated.read_back != readback::SOURCE {
        return Err(format!(
            "session {}: read back by {:?}, which isn't the runner's source of ngspice's instances",
            session.digest, stated.read_back
        ));
    }
    let several = session.members.len() > 1;
    let place = |seed: u32, shared: bool, rank: u32| HeldPlace {
        kind: EnumValue::from(HeldKind::READ_BACK),
        seed,
        shared,
        rank,
        ..Default::default()
    };
    let whole = readback::check(
        &BTreeMap::new(),
        &[],
        stated.negated,
        &stated.scales,
        coefficients,
        None,
        None,
    );
    let mut records = vec![HeldRecord {
        place: MessageField::some(place(0, several, 0)),
        whole: true,
        problems: whole.problems.clone(),
        ..Default::default()
    }];
    let seeds: BTreeSet<(bool, u32, u32)> = read
        .keys()
        .map(|&(shared, rank, seed, _)| (shared, rank, seed))
        .collect();
    let mut held = 0usize;
    for (shared, rank, seed) in seeds {
        let mut record = HeldRecord {
            place: MessageField::some(place(seed, shared, rank)),
            ..Default::default()
        };
        let mut instances = BTreeMap::new();
        for tag in readback::tags(seed, stated.negated) {
            let negated = tag.ends_with(readback::NEGATED);
            let Some(text) = read.get(&(shared, rank, seed, negated)) else {
                return Err(format!(
                    "session {}: seed {seed} lacks its read-back stress_{tag}.show",
                    session.digest
                ));
            };
            held += 1;
            if record.unread.is_empty() {
                match readback::shown(text, &format!("stress_{tag}.show")) {
                    Ok(found) => {
                        instances.insert(tag, found);
                    }
                    Err(words) => record.unread = words,
                }
            }
        }
        if record.unread.is_empty() && whole.problems.is_empty() {
            let found = readback::check(
                &instances,
                &[seed],
                stated.negated,
                &stated.scales,
                coefficients,
                Some(stated.mosfets),
                Some(stated.fingers),
            );
            record.counts = counts(&found);
            record.scales = found.scales;
            record.problems = found.problems;
        }
        records.push(record);
    }
    if held != read.len() {
        return Err(format!(
            "session {}: {} read-back(s) of no seed's record",
            session.digest,
            read.len() - held
        ));
    }
    Ok(records)
}

/// What the lister reads of a session of today's format: `session`, its
/// request in `request`, and its result in `result`, the directory of its
/// `session.binpb` and its plots' files; its plots' tables and its listings'
/// devices among its pool's `tables`; and its read-backs' records, held to
/// its members' netlists, of `expected`, by the PDKs' `facts`.
pub fn held_session(
    session: &StageSession,
    request: &Path,
    result: &Path,
    facts: &Facts,
    expected: &Expectations,
    tables: &mut PoolTables,
) -> Result<HeldSession, String> {
    let cells = &facts.cells;
    let bytes =
        std::fs::read(request).map_err(|e| format!("can't read {}: {e}", request.display()))?;
    if sha256_hex(&bytes) != session.digest {
        return Err(format!(
            "{}: its bytes aren't the session's digest {}",
            request.display(),
            session.digest
        ));
    }
    let request: SessionRequest = build_decode::decode(&bytes)
        .map_err(|e| format!("can't decode {}: {e}", request.display()))?;
    let deck =
        Deck::parse(&request.deck).map_err(|e| format!("session {}: {e}", session.digest))?;
    let found = result.join("session.binpb");
    let bytes =
        std::fs::read(&found).map_err(|e| format!("can't read {}: {e}", found.display()))?;
    let outcome: SessionResult = build_decode::decode(&bytes)
        .map_err(|e| format!("can't decode {}: {e}", found.display()))?;
    if outcome.request_digest != session.digest {
        return Err(format!(
            "{}: the result of {}, not of {}",
            found.display(),
            outcome.request_digest,
            session.digest
        ));
    }
    let mut texts: HashMap<&str, &[u8]> = HashMap::new();
    for waveform in &outcome.waveforms {
        if texts
            .insert(waveform.name.as_str(), waveform.raw.as_slice())
            .is_some()
        {
            return Err(format!(
                "{}: two outputs {:?}",
                found.display(),
                waveform.name
            ));
        }
    }
    let mut resolved = Resolutions::new();
    let mut read: BTreeMap<(bool, u32, u32, bool), &str> = BTreeMap::new();
    let mut files = Vec::with_capacity(request.outputs.len());
    let mut seeds: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); session.members.len()];
    for output in &request.outputs {
        let place = place_of(&output.name, session)?;
        let kind = kind_of(&place);
        let is_plot = matches!(
            kind,
            HeldKind::ANALYSIS | HeldKind::NOISE_TOTALS | HeldKind::CAPTURE
        );
        if is_plot == output.text {
            return Err(format!(
                "session {}: its output {:?} is {}a text output",
                session.digest,
                output.name,
                if output.text { "" } else { "not " }
            ));
        }
        if kind == HeldKind::ANALYSIS && !place.shared {
            seeds[place.rank as usize].insert(place.seed);
        }
        let content = if is_plot {
            let stem = output.name.strip_suffix(".raw").expect("a plot's name");
            let path = result.join(format!("{stem}.arrow"));
            Content::Plot(Box::new(held_plot(
                &path,
                &place,
                &deck,
                cells,
                &mut resolved,
                tables,
            )?))
        } else {
            let raw = texts
                .get(output.name.as_str())
                .ok_or_else(|| format!("{}: no output {:?}", found.display(), output.name))?;
            let text = std::str::from_utf8(raw)
                .map_err(|e| format!("{}: {:?} isn't UTF-8: {e}", found.display(), output.name))?;
            if kind == HeldKind::DEVICES {
                Content::Devices(Box::new(
                    held_devices(text, &deck, cells, tables)
                        .map_err(|e| format!("{}: {:?}: {e}", found.display(), output.name))?,
                ))
            } else {
                read.insert((place.shared, place.rank, place.seed, place.negated), text);
                Content::ReadBack(Box::new(held_read_back(text, &output.name)))
            }
        };
        files.push(HeldFile {
            place: MessageField::some(place),
            name: output.name.clone(),
            content: Some(content),
            ..Default::default()
        });
    }
    if texts.len() != request.outputs.iter().filter(|o| o.text).count() {
        return Err(format!(
            "{}: {} text outputs, where its request names {}",
            found.display(),
            texts.len(),
            request.outputs.iter().filter(|o| o.text).count()
        ));
    }
    Ok(HeldSession {
        set: set_of(session.mismatch).to_string(),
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
        records: held_records(session, &read, expected, &facts.coefficients)?,
        ..Default::default()
    })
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

/// What `session`'s netlist states of its read-backs, of `invocation`'s plan.
fn expected_of(session: &PreparedSession, invocation: &PreparedInvocation) -> Expected {
    // Every module's scales of every entry of it, as `check_read_back`
    // gathers them, each distinct one once, in order, as `check` reads
    // them: an invocation keeps an entry of each of its simulations, so
    // that two invocations of one member may keep it a different number of
    // times.
    let mut scales: Vec<f64> = Vec::new();
    for scale in invocation
        .stressed
        .iter()
        .filter(|found| {
            (found.digest.as_str(), found.mismatch_models)
                == (session.digest.as_str(), session.mismatch_models)
        })
        .flat_map(|found| &found.modules)
        .flat_map(|module| module.scales.iter().copied())
    {
        if !scales.contains(&scale) {
            scales.push(scale);
        }
    }
    scales.sort_by(f64::total_cmp);
    Expected {
        read_back: session.read_back.clone(),
        negated: session.mismatch_models,
        scales,
        mosfets: session.mosfets,
        fingers: session.fingers,
    }
}

/// What `session`'s netlist holds of the stress, which its invocation's
/// `stressed` gives of it; none where it reads nothing back and holds none.
fn netlisted(session: &PreparedSession, invocation: &PreparedInvocation) -> Option<HeldNetlisted> {
    let stressed: Vec<_> = invocation
        .stressed
        .iter()
        .filter(|found| {
            (found.digest.as_str(), found.mismatch_models)
                == (session.digest.as_str(), session.mismatch_models)
        })
        .collect();
    if session.read_back.is_empty() && stressed.is_empty() {
        return None;
    }
    let mut held = HeldNetlisted {
        read_back: session.read_back.clone(),
        mosfets: session.mosfets,
        fingers: session.fingers,
        ..Default::default()
    };
    if let Some(found) = stressed.first() {
        for module in &found.modules {
            held.instances += module.instances;
            held.scaled += module.scaled;
            held.scales.extend(module.scales.iter().copied());
        }
    }
    Some(held)
}

/// The simulation at `position` of `invocation`, of `session`, whose member's
/// session is `located` (its stage, its position there, and the member's
/// rank), and whose files are those of `found`, the session.
fn held_simulation(
    invocation: &PreparedInvocation,
    position: usize,
    session: &PreparedSession,
    located: (u32, u32, u32),
    found: &HeldSession,
) -> Result<HeldSimulation, String> {
    let (stage, at, rank) = located;
    let mut reads: Vec<(&HeldPlace, &str)> = found
        .files
        .iter()
        .filter_map(|file| {
            let place = file.place.as_option()?;
            ((place.shared || place.rank == rank) && place.seed == session.seed)
                .then_some((place, file.name.as_str()))
        })
        .collect();
    reads.sort_by_key(|(place, _)| read_order(place));
    let count = |kind: HeldKind| reads.iter().filter(|(p, _)| kind_of(p) == kind).count();
    let noise = session
        .plot_prefixes
        .iter()
        .filter(|prefix| prefix.as_str() == "noise spectral density curves")
        .count();
    let read_backs = if session.read_back.is_empty() {
        0
    } else if session.mismatch_models && session.seed > 0 {
        2
    } else {
        1
    };
    let expected = [
        (HeldKind::ANALYSIS, session.commands.len()),
        (HeldKind::NOISE_TOTALS, noise),
        (HeldKind::CAPTURE, 1),
        (HeldKind::DEVICES, 1),
        (HeldKind::READ_BACK, read_backs),
    ];
    for (kind, wanted) in expected {
        if count(kind) != wanted {
            return Err(format!(
                "{} simulation {position}: its session gives it {} file(s) of kind {kind:?}, where its plan gives {wanted}",
                invocation.id,
                count(kind)
            ));
        }
    }
    Ok(HeldSimulation {
        invocation: invocation.id.clone(),
        position: position as u32,
        set: set_of(session.mismatch_models).to_string(),
        key: session.digest.clone(),
        seed: session.seed,
        estimates: session.estimates.clone(),
        added: session.added.clone(),
        session_stage: stage,
        session: at,
        rank,
        reads: reads
            .into_iter()
            .map(|(place, file)| HeldRead {
                place: MessageField::some(place.clone()),
                file: file.to_string(),
                ..Default::default()
            })
            .collect(),
        netlisted: match netlisted(session, invocation) {
            Some(found) => MessageField::some(found),
            None => MessageField::default(),
        },
        ..Default::default()
    })
}

/// Where a pool's sessions' results are: each session's directory, by its
/// set (whether it deals mismatch) and its request's digest.
pub type SessionDirectories = BTreeMap<(bool, String), PathBuf>;

/// The held-equal listing of pool `label`, of rule `kind`, of today's
/// format: its stages `0..=final_stage` of `pool_dir`, which holds each
/// stage's merged plan and requests, its sessions' results in `results`, and
/// each column's identity of the PDKs' `cells`. Each stage's merged plan is
/// held to its embedded calibration batches as the symmetry readings hold
/// them (#178's check), before anything else of it is read.
pub fn held_pool(
    label: &str,
    kind: PoolKind,
    pool_dir: &Path,
    final_stage: u32,
    results: &SessionDirectories,
    facts: &Facts,
) -> Result<HeldPool, String> {
    let mut stages: Vec<HeldStage> = Vec::new();
    let mut tables = PoolTables::default();
    let mut previous: Option<Preparation> = None;
    // Each member's session, by its set and key: its stage, its position
    // there, and its rank.
    let mut located: HashMap<(bool, String), (u32, u32, u32)> = HashMap::new();
    for stage in 0..=final_stage {
        let at = |e: String| format!("{label} stage_{stage}: {e}");
        let plan = decode_plan(&pool_dir.join(format!("stage_{stage}.binpb"))).map_err(at)?;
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
        // What each member that the stage's simulations are states of its
        // netlist, alike of each simulation; an invocation that claims more
        // stages than the plan's is refused, as `list` refuses it.
        let mut expected = Expectations::new();
        for invocation in &plan.invocations {
            if invocation.stages > stage + 1 {
                return Err(at(format!(
                    "invocation {:?} has stages={} in stage_{stage}",
                    invocation.id, invocation.stages
                )));
            }
            if invocation.stages != stage + 1 {
                continue;
            }
            for session in &invocation.sessions {
                let found = expected_of(session, invocation);
                let key = (session.mismatch_models, session.digest.clone());
                match expected.get(&key) {
                    Some(known) if *known != found => {
                        return Err(at(format!(
                            "simulations of {} state its netlist's stress apart",
                            session.digest
                        )));
                    }
                    Some(_) => {}
                    None => {
                        expected.insert(key, found);
                    }
                }
            }
        }
        let mut sessions = Vec::new();
        for (index, session) in stage_sessions(previous.as_ref(), &plan)
            .map_err(at)?
            .iter()
            .enumerate()
        {
            let requests = if session.mismatch {
                "mismatch_requests"
            } else {
                "requests"
            };
            let request = pool_dir
                .join(format!("{requests}_{stage}"))
                .join(format!("{}.binpb", session.digest));
            let result = results
                .get(&(session.mismatch, session.digest.clone()))
                .ok_or_else(|| {
                    at(format!(
                        "no result of the {} session {} in the build's outputs",
                        set_of(session.mismatch),
                        session.digest
                    ))
                })?;
            sessions.push(
                held_session(session, &request, result, facts, &expected, &mut tables)
                    .map_err(at)?,
            );
            for (rank, member) in session.members.iter().enumerate() {
                let key = (session.mismatch, member.clone());
                if located
                    .insert(key, (stage, index as u32, rank as u32))
                    .is_some()
                {
                    return Err(at(format!("two sessions simulate {member}")));
                }
            }
        }
        let mut simulations = Vec::new();
        for invocation in &plan.invocations {
            if invocation.stages != stage + 1 {
                continue;
            }
            for (position, session) in invocation.sessions.iter().enumerate() {
                let key = (session.mismatch_models, session.digest.clone());
                let &found = located.get(&key).ok_or_else(|| {
                    at(format!(
                        "{} simulation {position}: no session of the stage or an earlier one simulates {}",
                        invocation.id, session.digest
                    ))
                })?;
                let held = if found.0 == stage {
                    &sessions[found.1 as usize]
                } else {
                    &stages[found.0 as usize].sessions[found.1 as usize]
                };
                simulations
                    .push(held_simulation(invocation, position, session, found, held).map_err(at)?);
            }
        }
        stages.push(HeldStage {
            stage: Some(stage),
            simulations,
            sessions,
            calibration_batches,
            ..Default::default()
        });
        previous = Some(plan);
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
/// stage's results, and the files of the PDKs' facts (`PDK_FACTS`).
#[derive(Debug, Default)]
pub struct HeldBuildEvents {
    pub sessions: BTreeMap<String, SessionDirectories>,
    pub facts: Vec<PathBuf>,
}

/// Reads Bazel's `--build_event_json_file` for `held`: of each pool of
/// `pools` its `default` output group's sessions' results under the solver
/// target's `results` and `mismatch_results`, each session's directory by
/// the file of its `session.binpb`, and the files of `PDK_FACTS`.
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
                    (name.starts_with(crate::SOLVER_OUTPUT_PREFIX)
                        && name.ends_with("/session.binpb"))
                        || name.starts_with("pdks/")
                })
                .collect();
            named.insert(set, (children, kept));
        }
        if let Some(completed) = id.target_completed
            && completed.aspect.as_deref().unwrap_or("").is_empty()
            && let Some(label) = completed.label
        {
            let label = crate::normalize_label(&label).to_string();
            if !wanted.contains(label.as_str()) && label != PDK_FACTS {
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
            let mismatch = match kind {
                "results" => false,
                "mismatch_results" => true,
                _ => continue,
            };
            let Some(digest) = child.strip_suffix("/session.binpb") else {
                continue;
            };
            let path = local(&name, &uri)?;
            let directory = path
                .parent()
                .ok_or_else(|| format!("{name}: no directory"))?
                .to_path_buf();
            if let Some(other) = sessions.insert((mismatch, digest.to_string()), directory.clone())
                && other != directory
            {
                return Err(format!(
                    "{pool}: the session {digest} is in two directories, {} and {}",
                    other.display(),
                    directory.display()
                ));
            }
        }
        found.sessions.insert((*pool).to_string(), sessions);
    }
    for (name, uri) in files_of(PDK_FACTS)? {
        if name.starts_with("pdks/") {
            found.facts.push(local(&name, &uri)?);
        }
    }
    found.facts.sort();
    found.facts.dedup();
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
