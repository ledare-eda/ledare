// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `pool_gate compare-held`: compares two held-equal listings (held.proto),
//! one pool of each at a time (docs/internal/simulations.md, "The held-equal
//! listing").
//!
//! Each side's pool is validated whole before anything of it is compared, so
//! that no listing that is malformed or ambiguous compares equal: a pool's
//! kind resolves, its stages are numbered from 0 in order, and every
//! simulation, session, file, record and read is unique by its key and has a
//! place of a known kind; every table, device and session that an entry
//! names is there, and a plot's values are its table's columns, of its role,
//! as a listing's values are its devices; and a simulation's session is of
//! its set and holds its key at its rank, and holds each file that it reads
//! at the read's place.
//!
//! The comparison then pairs pools by label, stages by number and
//! simulations by place. By default it pairs sessions by their sets and
//! their members' keys, and requires each simulation's key and rank, each
//! file's name and each session's deck to be the same. With
//! `pair_sessions_by_place`, for a change that renames sessions' members
//! (step 6's PR 6.3, which renames post-layout testbenches), it pairs a
//! session with the other side's whose ranks the same simulations' places
//! name, maps its ranks by them, and compares every file and record of it
//! by its mapped place, its deck, its outputs' names and its members' keys
//! aside; the keys that change it reports apart, as no difference.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;

use buffa::EnumValue;
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{
    HeldColumn, HeldDevice, HeldFile, HeldKind, HeldPlace, HeldPool, HeldRecord, HeldSession,
    HeldSimulation, HeldStage,
};

use crate::held::{HELD_FORMAT, HELD_FORMAT_BEFORE, HeldReader, MISMATCH, ORDINARY};
use crate::{pool_kind_rule_name, resolve_pool_kind};

/// How `compare_held` pairs sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldOptions {
    /// Pair sessions by the places of the simulations that name each of
    /// their ranks, rather than by their members' keys.
    pub pair_sessions_by_place: bool,
}

/// What `compare_held` found: how much it compared, each difference, up to
/// `MAX_REPORTED` of them in words with their count, and the members' keys
/// that a comparison by place found changed, which are no difference.
#[derive(Debug, Default)]
pub struct HeldComparison {
    pub pools: usize,
    pub stages: usize,
    pub simulations: usize,
    pub sessions: usize,
    pub files: usize,
    pub records: usize,
    pub differences: usize,
    pub reported: Vec<String>,
    pub renamed: usize,
    pub renames: Vec<String>,
}

/// The most differences, and renamed keys, that a comparison reports in
/// words.
pub const MAX_REPORTED: usize = 200;

impl HeldComparison {
    fn differ(&mut self, words: String) {
        self.differences += 1;
        if self.reported.len() < MAX_REPORTED {
            self.reported.push(words);
        }
    }

    fn rename(&mut self, words: String) {
        self.renamed += 1;
        if self.renames.len() < MAX_REPORTED {
            self.renames.push(words);
        }
    }

    pub fn passed(&self) -> bool {
        self.differences == 0
    }

    pub fn format_report(&self) -> String {
        let mut out = String::new();
        for line in &self.renames {
            let _ = writeln!(out, "renamed: {line}");
        }
        if self.renamed > self.renames.len() {
            let _ = writeln!(
                out,
                "renamed: ... and {} more",
                self.renamed - self.renames.len()
            );
        }
        for line in &self.reported {
            let _ = writeln!(out, "{line}");
        }
        if self.differences > self.reported.len() {
            let _ = writeln!(
                out,
                "... and {} more",
                self.differences - self.reported.len()
            );
        }
        let _ = writeln!(
            out,
            "Compared {} pool(s), {} stage(s), {} simulation(s), {} session(s), {} file(s), {} record(s){}: {}.",
            self.pools,
            self.stages,
            self.simulations,
            self.sessions,
            self.files,
            self.records,
            if self.renamed > 0 {
                format!(", {} member key(s) renamed", self.renamed)
            } else {
                String::new()
            },
            if self.passed() {
                "equal".to_string()
            } else {
                format!("{} difference(s)", self.differences)
            }
        );
        out
    }
}

/// The kind of `place`.
fn kind_of(place: &HeldPlace) -> HeldKind {
    match place.kind {
        EnumValue::Known(kind) => kind,
        EnumValue::Unknown(_) => HeldKind::HELD_KIND_UNSPECIFIED,
    }
}

/// The key of a file's or a read's place: whether shared, its member's
/// rank, its kind, seed and analysis, and whether of the negated circuit.
type PlaceKey = (bool, u32, i32, u32, u32, bool);

fn place_key(place: &HeldPlace) -> PlaceKey {
    (
        place.shared,
        place.rank,
        kind_of(place) as i32,
        place.seed,
        place.analysis,
        place.negated,
    )
}

/// The key of a record: whether of the whole netlist, whether shared, its
/// member's rank and its seed.
type RecordKey = (bool, bool, u32, u32);

fn record_key(record: &HeldRecord) -> RecordKey {
    let place = record.place.as_option().cloned().unwrap_or_default();
    (record.whole, place.shared, place.rank, place.seed)
}

/// A listed device's words, every field of it, for a difference.
fn device_words(device: &HeldDevice) -> String {
    format!(
        "[{}] {:?} of class {}, {} {:?} named {} of quantities {}",
        device.card.join(", "),
        device.piece,
        device.device_class,
        device.kind,
        device.model,
        device.written,
        device.quantities.join(" ")
    )
}

/// A record's words, by its key: the whole netlist's, or its seed's.
fn record_words(key: &RecordKey) -> String {
    if key.0 {
        "the whole netlist's record".to_string()
    } else {
        format!("the record of seed {}", key.3)
    }
}

/// A place's words: its member's or shared, its kind, seed and analysis.
fn place_words(place: &HeldPlace) -> String {
    let owner = if place.shared {
        "shared".to_string()
    } else {
        format!("rank {}", place.rank)
    };
    format!(
        "{owner} {:?} seed {} analysis {}{}",
        kind_of(place),
        place.seed,
        place.analysis,
        if place.negated { " negated" } else { "" }
    )
}

/// Holds `place`, of an entry `what` of a session of `members` members, to
/// what a place is: of a known kind, of a member's rank of the session or
/// shared by a session of several.
fn valid_place(place: Option<&HeldPlace>, members: usize, what: &str) -> Result<HeldPlace, String> {
    let Some(place) = place else {
        return Err(format!("{what} has no place"));
    };
    if !place.__buffa_unknown_fields.is_empty() {
        return Err(format!("{what}'s place has unknown fields"));
    }
    if matches!(kind_of(place), HeldKind::HELD_KIND_UNSPECIFIED) {
        return Err(format!("{what} is of no known kind ({:?})", place.kind));
    }
    if place.shared && (members < 2 || place.rank != 0) {
        return Err(format!(
            "{what} is shared, of rank {}, in a session of {members} member(s)",
            place.rank
        ));
    }
    if place.rank as usize >= members {
        return Err(format!(
            "{what} is of rank {}, in a session of {members} member(s)",
            place.rank
        ));
    }
    Ok(place.clone())
}

/// Holds `pool` whole to what a listing's pool is (the module's doc).
pub fn validate_pool(pool: &HeldPool) -> Result<(), String> {
    let label = &pool.label;
    let refused = |words: String| Err(format!("{label}: {words}"));
    match resolve_pool_kind(pool.kind) {
        Ok(_) => {}
        Err(words) => return refused(words),
    }
    if pool.stages.is_empty() {
        return refused("a pool of no stage".to_string());
    }
    for (number, stage) in pool.stages.iter().enumerate() {
        if stage.stage != Some(number as u32) {
            return refused(format!(
                "its stage at {number} is numbered {:?}: stages are numbered from 0, each once, in order",
                stage.stage
            ));
        }
    }
    for (number, table) in pool.tables.iter().enumerate() {
        if table.role.is_empty() || table.columns.is_empty() {
            return refused(format!("its table {number} has no role or no column"));
        }
    }
    // Each member, by its set and key, and the stage and session that
    // simulate it: one of the pool's, as a stage simulates a member that an
    // earlier stage simulated in that stage's session.
    let mut members: BTreeMap<(&str, &str), (usize, usize)> = BTreeMap::new();
    for (number, stage) in pool.stages.iter().enumerate() {
        let at = |words: String| format!("{label} stage {number}: {words}");
        let mut sessions = BTreeSet::new();
        for (index, session) in stage.sessions.iter().enumerate() {
            validate_session(pool, session).map_err(|e| at(format!("session {index}: {e}")))?;
            if !sessions.insert((session.set.clone(), session.members.clone())) {
                return Err(at(format!(
                    "two {} sessions of {}",
                    session.set,
                    session.members.join(" ")
                )));
            }
            for member in &session.members {
                if let Some((stage, other)) =
                    members.insert((&session.set, member), (number, index))
                {
                    return Err(at(format!(
                        "session {index} simulates the {} member {member}, which session {other} of stage {stage} simulates too",
                        session.set
                    )));
                }
            }
        }
        let mut places = BTreeSet::new();
        for sim in &stage.simulations {
            let what = format!("{} simulation {}", sim.invocation, sim.position);
            if !places.insert((sim.invocation.clone(), sim.position)) {
                return Err(at(format!("two simulations at {what}'s place")));
            }
            validate_simulation(pool, number as u32, sim)
                .map_err(|e| at(format!("{what}: {e}")))?;
        }
    }
    Ok(())
}

/// Holds `session` of `pool` to what a session is.
fn validate_session(pool: &HeldPool, session: &HeldSession) -> Result<(), String> {
    if session.set != ORDINARY && session.set != MISMATCH {
        return Err(format!("of no set: {:?}", session.set));
    }
    if session.members.is_empty() {
        return Err("of no member".to_string());
    }
    let mut named = BTreeSet::new();
    for member in &session.members {
        if member.is_empty() {
            return Err("of a member without a key".to_string());
        }
        if !named.insert(member) {
            return Err(format!("of the member {member} twice"));
        }
    }
    let members = session.members.len();
    if session.seeds.len() != members {
        return Err(format!(
            "seeds of {} member(s), of {members}",
            session.seeds.len()
        ));
    }
    let mut keys = BTreeSet::new();
    let mut names = BTreeSet::new();
    for file in &session.files {
        let place = valid_place(
            file.place.as_option(),
            members,
            &format!("its file {}", file.name),
        )?;
        if !keys.insert(place_key(&place)) {
            return Err(format!(
                "two files at {}, the second {}",
                place_words(&place),
                file.name
            ));
        }
        if !names.insert(file.name.clone()) {
            return Err(format!("two files named {}", file.name));
        }
        let kind = kind_of(&place);
        match (&file.content, kind) {
            (
                Some(Content::Plot(plot)),
                HeldKind::ANALYSIS | HeldKind::NOISE_TOTALS | HeldKind::CAPTURE,
            ) => {
                let Some(table) = pool.tables.get(plot.table as usize) else {
                    return Err(format!(
                        "its file {} names table {}, of {}",
                        file.name,
                        plot.table,
                        pool.tables.len()
                    ));
                };
                if plot.values.len() != table.columns.len() {
                    return Err(format!(
                        "its file {} holds {} columns' values, where its table has {} columns",
                        file.name,
                        plot.values.len(),
                        table.columns.len()
                    ));
                }
                if table.role != plot.role {
                    return Err(format!(
                        "its file {} is a plot of role {:?}, and its table of {:?}",
                        file.name, plot.role, table.role
                    ));
                }
            }
            (Some(Content::Devices(devices)), HeldKind::DEVICES) => {
                if devices.values.len() != devices.devices.len() {
                    return Err(format!(
                        "its file {} holds {} devices' values, of {} devices",
                        file.name,
                        devices.values.len(),
                        devices.devices.len()
                    ));
                }
                if !devices.solved && !devices.devices.is_empty() {
                    return Err(format!(
                        "its file {} lists devices of no operating point",
                        file.name
                    ));
                }
                if let Some(index) = devices
                    .devices
                    .iter()
                    .find(|&&index| index as usize >= pool.devices.len())
                {
                    return Err(format!(
                        "its file {} names device {index}, of {}",
                        file.name,
                        pool.devices.len()
                    ));
                }
            }
            (Some(Content::ReadBack(_)), HeldKind::READ_BACK) => {}
            _ => {
                return Err(format!(
                    "its file {} of kind {kind:?} holds no content of its kind",
                    file.name
                ));
            }
        }
    }
    // Its files are its outputs, in their order.
    if session
        .outputs
        .iter()
        .ne(session.files.iter().map(|file| &file.name))
    {
        return Err(format!(
            "its outputs are {}, and its files {}",
            session.outputs.join(" "),
            session
                .files
                .iter()
                .map(|file| file.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    let mut records = BTreeSet::new();
    for record in &session.records {
        let place = valid_place(record.place.as_option(), members, "a record")?;
        if kind_of(&place) != HeldKind::READ_BACK || place.analysis != 0 || place.negated {
            return Err(format!("a record at {}", place_words(&place)));
        }
        if record.whole && place.seed != 0 {
            return Err(format!("the whole netlist's record of seed {}", place.seed));
        }
        if !records.insert(record_key(record)) {
            return Err(format!("two records at {}", place_words(&place)));
        }
    }
    Ok(())
}

/// Holds `sim`, of stage `stage` of `pool`, to what a simulation is: its
/// session, of an earlier stage or its own, is of its set and holds its key
/// at its rank, and holds each file that it reads at the read's place.
fn validate_simulation(pool: &HeldPool, stage: u32, sim: &HeldSimulation) -> Result<(), String> {
    if sim.set != ORDINARY && sim.set != MISMATCH {
        return Err(format!("of no set: {:?}", sim.set));
    }
    if sim.session_stage > stage {
        return Err(format!(
            "its session is of a later stage, {}",
            sim.session_stage
        ));
    }
    let Some(session) = session_at(pool, sim.session_stage, sim.session) else {
        return Err(format!(
            "its session, {} of stage {}, isn't in its listing",
            sim.session, sim.session_stage
        ));
    };
    if session.set != sim.set {
        return Err(format!(
            "its session is of the set {}, it of {}",
            session.set, sim.set
        ));
    }
    if session.members.get(sim.rank as usize) != Some(&sim.key) {
        return Err(format!(
            "its session holds {:?} at its rank {}, not its key {}",
            session.members.get(sim.rank as usize),
            sim.rank,
            sim.key
        ));
    }
    let mut keys = BTreeSet::new();
    for read in &sim.reads {
        let place = valid_place(
            read.place.as_option(),
            session.members.len(),
            &format!("its read {}", read.file),
        )?;
        if place.seed != sim.seed || (!place.shared && place.rank != sim.rank) {
            return Err(format!(
                "it reads {} at {}, not of its seed {} and rank {}",
                read.file,
                place_words(&place),
                sim.seed,
                sim.rank
            ));
        }
        if !keys.insert(place_key(&place)) {
            return Err(format!("it reads twice at {}", place_words(&place)));
        }
        match session.files.iter().find(|file| file.name == read.file) {
            Some(file) if file.place.as_option() == Some(&place) => {}
            Some(_) => {
                return Err(format!(
                    "it reads {} at {}, which its session holds elsewhere",
                    read.file,
                    place_words(&place)
                ));
            }
            None => return Err(format!("it reads {}, which its session lacks", read.file)),
        }
    }
    Ok(())
}

/// The session at `stage`, `index` of `pool`, if any.
fn session_at(pool: &HeldPool, stage: u32, index: u32) -> Option<&HeldSession> {
    pool.stages
        .get(stage as usize)
        .and_then(|found| found.sessions.get(index as usize))
}

/// A column's words, for a difference: its identity, its kind and part.
fn column_words(column: &HeldColumn) -> String {
    format!(
        "{} of [{}] ({}, {}{})",
        column.quantity,
        column.path.join(", "),
        column.kind,
        column.unit,
        if column.part.is_empty() {
            String::new()
        } else {
            format!(", {}", column.part)
        }
    )
}

/// The differences between the contents of file `a` of pool `a_pool` and
/// file `b` of `b_pool`, both validated, in words, after `at`.
fn content_differences(
    at: &str,
    a: &HeldFile,
    a_pool: &HeldPool,
    b: &HeldFile,
    b_pool: &HeldPool,
) -> Vec<String> {
    let mut found = Vec::new();
    match (&a.content, &b.content) {
        (Some(Content::Plot(a_plot)), Some(Content::Plot(b_plot))) => {
            if (&a_plot.plot, &a_plot.role, a_plot.points)
                != (&b_plot.plot, &b_plot.role, b_plot.points)
            {
                found.push(format!(
                    "{at}: plot {:?} ({}) of {} points, and {:?} ({}) of {}",
                    a_plot.plot,
                    a_plot.role,
                    a_plot.points,
                    b_plot.plot,
                    b_plot.role,
                    b_plot.points
                ));
            }
            let a_columns = &a_pool.tables[a_plot.table as usize].columns;
            let b_columns = &b_pool.tables[b_plot.table as usize].columns;
            if a_columns.len() != b_columns.len() {
                found.push(format!(
                    "{at}: {} columns, and {}",
                    a_columns.len(),
                    b_columns.len()
                ));
                return found;
            }
            for (index, (a_column, b_column)) in a_columns.iter().zip(b_columns).enumerate() {
                if a_column != b_column {
                    found.push(format!(
                        "{at}: column {index} is {} ({:?}), and {} ({:?})",
                        column_words(a_column),
                        a_column.written,
                        column_words(b_column),
                        b_column.written
                    ));
                } else if a_plot.values[index] != b_plot.values[index] {
                    found.push(format!(
                        "{at}: column {index}, {}, holds other values",
                        column_words(a_column)
                    ));
                }
            }
        }
        (Some(Content::Devices(a_devices)), Some(Content::Devices(b_devices))) => {
            if a_devices.solved != b_devices.solved
                || a_devices.devices.len() != b_devices.devices.len()
            {
                found.push(format!(
                    "{at}: {} {} devices, and {} {}",
                    if a_devices.solved {
                        "solved,"
                    } else {
                        "unsolved,"
                    },
                    a_devices.devices.len(),
                    if b_devices.solved {
                        "solved,"
                    } else {
                        "unsolved,"
                    },
                    b_devices.devices.len()
                ));
                return found;
            }
            for (index, (a_index, b_index)) in
                a_devices.devices.iter().zip(&b_devices.devices).enumerate()
            {
                let a_device = &a_pool.devices[*a_index as usize];
                let b_device = &b_pool.devices[*b_index as usize];
                if a_device != b_device {
                    found.push(format!(
                        "{at}: device {index} is {}, and {}",
                        device_words(a_device),
                        device_words(b_device)
                    ));
                } else if a_devices.values[index] != b_devices.values[index] {
                    found.push(format!(
                        "{at}: device {index}, [{}] {:?}, holds other values",
                        a_device.card.join(", "),
                        a_device.piece
                    ));
                }
            }
        }
        (Some(Content::ReadBack(a_read)), Some(Content::ReadBack(b_read))) => {
            if a_read != b_read {
                found.push(format!(
                    "{at}: a read-back of {} instances ({} BSIM4's, {} fingers){}, and of {} ({}, {}){}",
                    a_read.instances,
                    a_read.bsim4,
                    a_read.fingers,
                    if a_read.unread.is_empty() {
                        ""
                    } else {
                        ", unread"
                    },
                    b_read.instances,
                    b_read.bsim4,
                    b_read.fingers,
                    if b_read.unread.is_empty() {
                        ""
                    } else {
                        ", unread"
                    },
                ));
            }
        }
        _ => found.push(format!("{at}: files of different kinds")),
    }
    found
}

/// The differences between records `a` and `b`, in words, after `at`.
fn record_differences(at: &str, a: &HeldRecord, b: &HeldRecord) -> Option<String> {
    let bits = |record: &HeldRecord| -> Vec<u64> {
        record.scales.iter().map(|scale| scale.to_bits()).collect()
    };
    let words = |record: &HeldRecord| {
        (
            record.unread.clone(),
            record
                .counts
                .iter()
                .map(|c| (c.name.clone(), c.count))
                .collect::<Vec<_>>(),
            bits(record),
            record.problems.clone(),
        )
    };
    (words(a) != words(b)).then(|| {
        format!(
            "{at}: a record of counts {:?}, scales {:?}, {} problem(s){}, and of counts {:?}, scales {:?}, {} problem(s){}",
            words(a).1,
            a.scales,
            a.problems.len(),
            if a.unread.is_empty() { "" } else { ", unread" },
            words(b).1,
            b.scales,
            b.problems.len(),
            if b.unread.is_empty() { "" } else { ", unread" },
        )
    })
}

/// A simulation's fields that both comparisons hold equal: its set, seed,
/// estimates, added cells, netlist's stress and its session's stage.
fn held_fields(sim: &HeldSimulation) -> impl PartialEq + std::fmt::Debug {
    (
        sim.set.clone(),
        sim.seed,
        sim.estimates.clone(),
        sim.added.clone(),
        sim.netlisted.as_option().cloned(),
        sim.session_stage,
    )
}

/// Compares two listings' pools of one label, both validated.
fn compare_pools(a: &HeldPool, b: &HeldPool, options: HeldOptions, found: &mut HeldComparison) {
    found.pools += 1;
    let label = &a.label;
    let kinds = (resolve_pool_kind(a.kind), resolve_pool_kind(b.kind));
    if kinds.0 != kinds.1 {
        found.differ(format!(
            "{label}: of kind {}, and {}",
            kinds.0.map_or("unknown", pool_kind_rule_name),
            kinds.1.map_or("unknown", pool_kind_rule_name)
        ));
    }
    if a.stages.len() != b.stages.len() {
        found.differ(format!(
            "{label}: {} stages, and {}",
            a.stages.len(),
            b.stages.len()
        ));
    }
    // Validated, a pool's stages are numbered by their positions.
    let ranks = if options.pair_sessions_by_place {
        Some(pair_sessions(a, b, found))
    } else {
        None
    };
    for (number, (a_stage, b_stage)) in a.stages.iter().zip(&b.stages).enumerate() {
        found.stages += 1;
        let at = format!("{label} stage {number}");
        if a_stage.calibration_batches != b_stage.calibration_batches {
            found.differ(format!(
                "{at}: {} calibration batches, and {}",
                a_stage.calibration_batches, b_stage.calibration_batches
            ));
        }
        compare_simulations(&at, a, a_stage, b, b_stage, options, found);
        match &ranks {
            None => compare_sessions(&at, a, a_stage, b, b_stage, found),
            Some(paired) => {
                for ((stage, a_index), (b_index, ranks)) in paired {
                    if *stage == number as u32 {
                        compare_session_pair(
                            &at,
                            a,
                            &a_stage.sessions[*a_index as usize],
                            b,
                            &b_stage.sessions[*b_index as usize],
                            ranks,
                            found,
                        );
                    }
                }
            }
        }
    }
}

/// The records that `sim` rests on, of `session`: its member's whole
/// netlist's, and its seed's, of its rank or shared, by their keys.
fn records_of<'a>(
    sim: &HeldSimulation,
    session: &'a HeldSession,
) -> BTreeMap<(bool, bool), &'a HeldRecord> {
    session
        .records
        .iter()
        .filter_map(|record| {
            let place = record.place.as_option()?;
            ((place.shared || place.rank == sim.rank) && (record.whole || place.seed == sim.seed))
                .then_some(((record.whole, place.shared), record))
        })
        .collect()
}

/// Compares two stages' simulations, paired by their places, and of each
/// pair what it reads and the records that it rests on, by their places.
fn compare_simulations(
    at: &str,
    a_pool: &HeldPool,
    a: &HeldStage,
    b_pool: &HeldPool,
    b: &HeldStage,
    options: HeldOptions,
    found: &mut HeldComparison,
) {
    let places = |stage: &HeldStage| -> BTreeMap<(String, u32), usize> {
        stage
            .simulations
            .iter()
            .enumerate()
            .map(|(index, sim)| ((sim.invocation.clone(), sim.position), index))
            .collect()
    };
    let a_places = places(a);
    let b_places = places(b);
    let strict = !options.pair_sessions_by_place;
    for (place, &a_index) in &a_places {
        let Some(&b_index) = b_places.get(place) else {
            found.differ(format!("{at}: {} simulation {} is gone", place.0, place.1));
            continue;
        };
        found.simulations += 1;
        let a_sim = &a.simulations[a_index];
        let b_sim = &b.simulations[b_index];
        let here = format!("{at}: {} simulation {}", place.0, place.1);
        let renamed = (&a_sim.key, a_sim.rank) != (&b_sim.key, b_sim.rank);
        if held_fields(a_sim) != held_fields(b_sim) || (strict && renamed) {
            found.differ(format!(
                "{here}: {} {} rank {} seed {} estimates {:?} added {:?} at stage {}, and {} {} rank {} seed {} estimates {:?} added {:?} at stage {}{}",
                a_sim.set,
                a_sim.key,
                a_sim.rank,
                a_sim.seed,
                a_sim.estimates,
                a_sim.added,
                a_sim.session_stage,
                b_sim.set,
                b_sim.key,
                b_sim.rank,
                b_sim.seed,
                b_sim.estimates,
                b_sim.added,
                b_sim.session_stage,
                if a_sim.netlisted != b_sim.netlisted {
                    ", their netlists' stress differing"
                } else {
                    ""
                }
            ));
        }
        // Its bindings, which a listing of format 1 has none of
        // (`cross_format`).
        if !a_sim.bindings_sha256.is_empty()
            && !b_sim.bindings_sha256.is_empty()
            && a_sim.bindings_sha256 != b_sim.bindings_sha256
        {
            found.differ(format!(
                "{here}: its bindings {} differ from {}",
                a_sim.bindings_sha256, b_sim.bindings_sha256
            ));
        }
        // Validated, each simulation's session and each file that it reads
        // are in its listing.
        let a_session = session_at(a_pool, a_sim.session_stage, a_sim.session).expect("validated");
        let b_session = session_at(b_pool, b_sim.session_stage, b_sim.session).expect("validated");
        // By their places, of the member's own or shared, and in a strict
        // comparison of the member's rank and by their files' names too.
        let reads = |sim: &HeldSimulation| -> BTreeMap<PlaceKey, String> {
            sim.reads
                .iter()
                .map(|read| {
                    let mut key = place_key(read.place.as_option().expect("validated"));
                    if !strict {
                        key.1 = 0;
                    }
                    (key, read.file.clone())
                })
                .collect()
        };
        let a_reads = reads(a_sim);
        let b_reads = reads(b_sim);
        if a_reads.keys().ne(b_reads.keys()) {
            found.differ(format!(
                "{here}: it reads {} files, and {}, of other places",
                a_reads.len(),
                b_reads.len()
            ));
            continue;
        }
        for (key, a_name) in &a_reads {
            let b_name = &b_reads[key];
            if strict && a_name != b_name {
                found.differ(format!("{here}: it reads {a_name}, and {b_name}"));
            }
            let named = |session: &HeldSession, name: &str| -> HeldFile {
                session
                    .files
                    .iter()
                    .find(|file| file.name == name)
                    .cloned()
                    .expect("validated")
            };
            for words in content_differences(
                &format!("{here}: {a_name}"),
                &named(a_session, a_name),
                a_pool,
                &named(b_session, b_name),
                b_pool,
            ) {
                found.differ(words);
            }
        }
        let a_records = records_of(a_sim, a_session);
        let b_records = records_of(b_sim, b_session);
        if a_records.keys().ne(b_records.keys()) {
            found.differ(format!(
                "{here}: it rests on {} records, and {}, of other places",
                a_records.len(),
                b_records.len()
            ));
            continue;
        }
        // Each record is counted once, of its session, as each file is.
        for (key, a_record) in &a_records {
            let words = if key.0 {
                "the whole netlist's record"
            } else {
                "its seed's record"
            };
            if let Some(words) =
                record_differences(&format!("{here}: {words}"), a_record, b_records[key])
            {
                found.differ(words);
            }
        }
    }
    for place in b_places.keys() {
        if !a_places.contains_key(place) {
            found.differ(format!("{at}: {} simulation {} is new", place.0, place.1));
        }
    }
}

/// Compares the files and records of session `a` of `a_pool` with those of
/// `b` of `b_pool`, each at its place, a member's own of rank `r` of `a`
/// paired with that of rank `ranks[r]` of `b`, and in a `strict` comparison
/// of the same name.
#[allow(clippy::too_many_arguments)]
fn compare_contents(
    here: &str,
    a_pool: &HeldPool,
    a: &HeldSession,
    b_pool: &HeldPool,
    b: &HeldSession,
    ranks: &[u32],
    strict: bool,
    found: &mut HeldComparison,
) {
    let mapped = |place: &HeldPlace| -> PlaceKey {
        let mut key = place_key(place);
        if !place.shared {
            key.1 = ranks[place.rank as usize];
        }
        key
    };
    let a_files: BTreeMap<PlaceKey, &HeldFile> = a
        .files
        .iter()
        .map(|file| (mapped(file.place.as_option().expect("validated")), file))
        .collect();
    let b_files: BTreeMap<PlaceKey, &HeldFile> = b
        .files
        .iter()
        .map(|file| (place_key(file.place.as_option().expect("validated")), file))
        .collect();
    for (key, a_file) in &a_files {
        let Some(b_file) = b_files.get(key) else {
            found.differ(format!("{here}: its file {} is gone", a_file.name));
            continue;
        };
        found.files += 1;
        if strict && a_file.name != b_file.name {
            found.differ(format!(
                "{here}: its file {} is named {}",
                a_file.name, b_file.name
            ));
        }
        let words = place_words(a_file.place.as_option().expect("validated"));
        for difference in content_differences(
            &format!("{here}: {} ({words})", a_file.name),
            a_file,
            a_pool,
            b_file,
            b_pool,
        ) {
            found.differ(difference);
        }
    }
    for (key, b_file) in &b_files {
        if !a_files.contains_key(key) {
            found.differ(format!("{here}: its file {} is new", b_file.name));
        }
    }
    let mapped_record = |record: &HeldRecord| -> RecordKey {
        let mut key = record_key(record);
        if !key.1 {
            key.2 = ranks[key.2 as usize];
        }
        key
    };
    let a_records: BTreeMap<RecordKey, &HeldRecord> = a
        .records
        .iter()
        .map(|record| (mapped_record(record), record))
        .collect();
    let b_records: BTreeMap<RecordKey, &HeldRecord> = b
        .records
        .iter()
        .map(|record| (record_key(record), record))
        .collect();
    for (key, a_record) in &a_records {
        let Some(b_record) = b_records.get(key) else {
            found.differ(format!("{here}: {} is gone", record_words(key)));
            continue;
        };
        found.records += 1;
        if let Some(words) = record_differences(
            &format!("{here}: {}", record_words(key)),
            a_record,
            b_record,
        ) {
            found.differ(words);
        }
    }
    for key in b_records.keys() {
        if !a_records.contains_key(key) {
            found.differ(format!("{here}: {} is new", record_words(key)));
        }
    }
}

/// Compares two stages' sessions, paired by their sets and their members'
/// keys, and of each pair its deck, `.spiceinit`, outputs, members' seeds,
/// and every file and record, by its place.
fn compare_sessions(
    at: &str,
    a_pool: &HeldPool,
    a: &HeldStage,
    b_pool: &HeldPool,
    b: &HeldStage,
    found: &mut HeldComparison,
) {
    let keyed = |stage: &HeldStage| -> BTreeMap<(String, Vec<String>), usize> {
        stage
            .sessions
            .iter()
            .enumerate()
            .map(|(index, session)| ((session.set.clone(), session.members.clone()), index))
            .collect()
    };
    let a_keys = keyed(a);
    let b_keys = keyed(b);
    for (key, &a_index) in &a_keys {
        let here = format!("{at}: the {} session of {}", key.0, key.1.join(" "));
        let Some(&b_index) = b_keys.get(key) else {
            found.differ(format!("{here} is gone"));
            continue;
        };
        found.sessions += 1;
        let a_session = &a.sessions[a_index];
        let b_session = &b.sessions[b_index];
        if a_session.deck_sha256 != b_session.deck_sha256 {
            found.differ(format!("{here}: its deck differs"));
        }
        if a_session.spiceinit_sha256 != b_session.spiceinit_sha256 {
            found.differ(format!("{here}: its .spiceinit differs"));
        }
        if a_session.outputs != b_session.outputs {
            found.differ(format!(
                "{here}: its outputs are {}, and {}",
                a_session.outputs.join(" "),
                b_session.outputs.join(" ")
            ));
        }
        if a_session.seeds != b_session.seeds {
            found.differ(format!("{here}: its members' seeds differ"));
        }
        let ranks: Vec<u32> = (0..a_session.members.len() as u32).collect();
        compare_contents(
            &here, a_pool, a_session, b_pool, b_session, &ranks, true, found,
        );
    }
    for key in b_keys.keys() {
        if !a_keys.contains_key(key) {
            found.differ(format!(
                "{at}: the {} session of {} is new",
                key.0,
                key.1.join(" ")
            ));
        }
    }
}

/// The places of simulations, each by its stage, invocation and position.
type Places = BTreeSet<(u32, String, u32)>;

/// Each session of `pool`, by its stage and position: the places of the
/// simulations that name each of its ranks, by rank.
fn session_places(pool: &HeldPool) -> BTreeMap<(u32, u32), Vec<Places>> {
    let mut found: BTreeMap<(u32, u32), Vec<Places>> = BTreeMap::new();
    for (number, stage) in pool.stages.iter().enumerate() {
        for (index, session) in stage.sessions.iter().enumerate() {
            found.insert(
                (number as u32, index as u32),
                vec![BTreeSet::new(); session.members.len()],
            );
        }
    }
    for (number, stage) in pool.stages.iter().enumerate() {
        for sim in &stage.simulations {
            if let Some(ranks) = found.get_mut(&(sim.session_stage, sim.session)) {
                ranks[sim.rank as usize].insert((
                    number as u32,
                    sim.invocation.clone(),
                    sim.position,
                ));
            }
        }
    }
    found
}

/// Pairs `a`'s sessions with `b`'s by the places of the simulations that
/// name each of their ranks: each of `a`'s sessions, by its stage and
/// position, with its pair's position and each of its ranks' pair's rank.
/// A session that pairs with none, or a rank that no simulation names, is a
/// difference; each member whose key the pair changes is reported apart.
#[allow(clippy::type_complexity)]
fn pair_sessions(
    a: &HeldPool,
    b: &HeldPool,
    found: &mut HeldComparison,
) -> BTreeMap<(u32, u32), (u32, Vec<u32>)> {
    let label = &a.label;
    let a_places = session_places(a);
    let b_places = session_places(b);
    // `b`'s sessions by their stages, sets and their ranks' places; those
    // that pair with none for a rank that no simulation names, reported
    // once, here.
    let mut b_by: BTreeMap<(u32, String, BTreeSet<Places>), u32> = BTreeMap::new();
    let mut taken: BTreeSet<(u32, u32)> = BTreeSet::new();
    for ((stage, index), ranks) in &b_places {
        let session = &b.stages[*stage as usize].sessions[*index as usize];
        if ranks.iter().any(BTreeSet::is_empty) {
            taken.insert((*stage, *index));
            found.differ(format!(
                "{label} stage {stage}: after, the {} session of {} has a member that no simulation names",
                session.set,
                session.members.join(" ")
            ));
            continue;
        }
        b_by.insert(
            (*stage, session.set.clone(), ranks.iter().cloned().collect()),
            *index,
        );
    }
    let mut paired = BTreeMap::new();
    for ((stage, index), ranks) in &a_places {
        let session = &a.stages[*stage as usize].sessions[*index as usize];
        let here = format!(
            "{label} stage {stage}: the {} session of {}",
            session.set,
            session.members.join(" ")
        );
        if ranks.iter().any(BTreeSet::is_empty) {
            found.differ(format!("{here} has a member that no simulation names"));
            continue;
        }
        let key = (*stage, session.set.clone(), ranks.iter().cloned().collect());
        let Some(&b_index) = b_by.get(&key) else {
            found.differ(format!(
                "{here} pairs with no session that the same simulations name"
            ));
            continue;
        };
        taken.insert((*stage, b_index));
        let b_ranks = &b_places[&(*stage, b_index)];
        let b_session = &b.stages[*stage as usize].sessions[b_index as usize];
        let mapped: Vec<u32> = ranks
            .iter()
            .map(|places| {
                b_ranks
                    .iter()
                    .position(|other| other == places)
                    .expect("paired by these places") as u32
            })
            .collect();
        for (rank, &other) in mapped.iter().enumerate() {
            let (before, after) = (&session.members[rank], &b_session.members[other as usize]);
            if before != after {
                found.rename(format!(
                    "{label} stage {stage}: {} member {before} (rank {rank}) is {after} (rank {other})",
                    session.set
                ));
            }
        }
        paired.insert((*stage, *index), (b_index, mapped));
    }
    for (stage, index) in b_places.keys() {
        if !taken.contains(&(*stage, *index)) {
            let session = &b.stages[*stage as usize].sessions[*index as usize];
            found.differ(format!(
                "{label} stage {stage}: the {} session of {} is new, of simulations that no session before names",
                session.set,
                session.members.join(" ")
            ));
        }
    }
    paired
}

/// Compares a pair of sessions that their simulations' places pair: their
/// `.spiceinit` and members' seeds, mapped by rank, and every file and
/// record by its mapped place; their decks, outputs' names, files' names and
/// members' keys aside.
fn compare_session_pair(
    at: &str,
    a_pool: &HeldPool,
    a: &HeldSession,
    b_pool: &HeldPool,
    b: &HeldSession,
    ranks: &[u32],
    found: &mut HeldComparison,
) {
    found.sessions += 1;
    let here = format!("{at}: the {} session of {}", a.set, a.members.join(" "));
    if a.spiceinit_sha256 != b.spiceinit_sha256 {
        found.differ(format!("{here}: its .spiceinit differs"));
    }
    for (rank, &other) in ranks.iter().enumerate() {
        if a.seeds[rank] != b.seeds[other as usize] {
            found.differ(format!("{here}: its member of rank {rank}'s seeds differ"));
        }
    }
    compare_contents(&here, a_pool, a, b_pool, b, ranks, false, found);
}

/// The next pool of `reader`, the listing of `side`, validated.
fn next<R: Read>(reader: &mut HeldReader<R>, side: &str) -> Result<Option<HeldPool>, String> {
    let pool = reader.next_pool()?;
    if let Some(pool) = &pool {
        validate_pool(pool).map_err(|e| format!("{side}: {e}"))?;
    }
    Ok(pool)
}

/// Compares two listings of one format, read one pool of each at a time,
/// each validated whole first (`validate_pool`); refused: listings of
/// another format, of none, or a pool that isn't valid, naming its side.
pub fn compare_held<A: Read, B: Read>(
    a: &mut HeldReader<A>,
    b: &mut HeldReader<B>,
    options: HeldOptions,
) -> Result<HeldComparison, String> {
    let mut found = HeldComparison::default();
    let mut a_pool = next(a, "before")?;
    let mut b_pool = next(b, "after")?;
    let formats = (a.format(), b.format());
    let across = match formats {
        (Some(HELD_FORMAT), Some(HELD_FORMAT)) => false,
        (Some(HELD_FORMAT_BEFORE), Some(HELD_FORMAT)) => true,
        _ => {
            return Err(format!(
                "compare-held compares two listings of format {HELD_FORMAT}, or one of \
                 format {HELD_FORMAT_BEFORE} before one of {HELD_FORMAT}, not of {:?} and {:?}",
                formats.0, formats.1
            ));
        }
    };
    let held =
        |pool: Option<HeldPool>| pool.map(|pool| if across { cross_format(pool) } else { pool });
    a_pool = held(a_pool);
    b_pool = held(b_pool);
    if a_pool.is_none() || b_pool.is_none() {
        return Err("a listing holds no pool".to_string());
    }
    loop {
        match (a_pool.take(), b_pool.take()) {
            (None, None) => break,
            (Some(pool), None) => {
                found.differ(format!("{}: the pool is gone", pool.label));
                a_pool = held(next(a, "before")?);
            }
            (None, Some(pool)) => {
                found.differ(format!("{}: the pool is new", pool.label));
                b_pool = held(next(b, "after")?);
            }
            (Some(x), Some(y)) => match x.label.cmp(&y.label) {
                std::cmp::Ordering::Less => {
                    found.differ(format!("{}: the pool is gone", x.label));
                    b_pool = Some(y);
                    a_pool = held(next(a, "before")?);
                }
                std::cmp::Ordering::Greater => {
                    found.differ(format!("{}: the pool is new", y.label));
                    a_pool = Some(x);
                    b_pool = held(next(b, "after")?);
                }
                std::cmp::Ordering::Equal => {
                    compare_pools(&x, &y, options, &mut found);
                    a_pool = held(next(a, "before")?);
                    b_pool = held(next(b, "after")?);
                }
            },
        }
    }
    Ok(found)
}

/// `pool` with what only one format writes cleared, so that a listing of the
/// format before step 6 compares with one of step 6's on what step 6 holds
/// equal (proposals/done/pdk_packages.md, "Step 6's gate"): of each column,
/// what ngspice wrote, its name and its raw kind, which the resolver named
/// apart of the deck before and which the compile program's table gives after;
/// of each plot, its name, ngspice's before and its role's after; of each
/// device, ngspice's name; and of each read-back's file, what the lister
/// before read of ngspice's text, which the solve program keeps of none since
/// step 6, as its seed's record holds what it found; and of each simulation,
/// its bindings, which the format before had none of. Every identity, kind,
/// unit, part, value, count, scale and problem stays.
pub fn cross_format(mut pool: HeldPool) -> HeldPool {
    for table in &mut pool.tables {
        for column in &mut table.columns {
            column.written.clear();
            column.written_kind.clear();
        }
    }
    for device in &mut pool.devices {
        device.written.clear();
    }
    for stage in &mut pool.stages {
        for simulation in &mut stage.simulations {
            simulation.bindings_sha256.clear();
        }
        for session in &mut stage.sessions {
            for file in &mut session.files {
                match &mut file.content {
                    Some(Content::Plot(plot)) => plot.plot.clear(),
                    Some(Content::ReadBack(read_back)) => **read_back = Default::default(),
                    _ => {}
                }
            }
        }
    }
    pool
}
