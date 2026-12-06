// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `compare-held` on the listing of held_tests.rs's synthetic pool and on
//! mutations of it: each difference reported, each listing that is malformed
//! or ambiguous refused before it is compared, and the comparison by place of
//! a change that renames a session's members.

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{
    HeldDevices, HeldKind, HeldPlot, HeldPool, HeldSeeds, PoolKind,
};

use crate::compare_held::{HeldComparison, HeldOptions, compare_held};
use crate::held::{HELD_FORMAT, HELD_FORMAT_BEFORE, HeldReader, HeldWriter};
use crate::held_tests::{K1, K2, listed};
use crate::tests::TestDir;

const K3: &str = "3333333333333333333333333333333333333333333333333333333333333333";

/// A mutation of a pool, and the words that refuse it.
type Mutation = (&'static str, Box<dyn Fn(&mut HeldPool)>);

/// `pools` written to a listing at `path`.
fn write_listing(path: &Path, pools: &[&HeldPool]) {
    let mut writer = HeldWriter::create(path, HELD_FORMAT).unwrap();
    for pool in pools {
        writer.pool(pool).unwrap();
    }
    assert!(writer.finish().unwrap() > 0);
}

/// `a` and `b`, each written to a listing, compared.
fn compared_with(
    dir: &Path,
    a: &[&HeldPool],
    b: &[&HeldPool],
    options: HeldOptions,
) -> Result<HeldComparison, String> {
    let (before, after) = (dir.join("before.binpb"), dir.join("after.binpb"));
    write_listing(&before, a);
    write_listing(&after, b);
    compare_held(
        &mut HeldReader::open(&before).unwrap(),
        &mut HeldReader::open(&after).unwrap(),
        options,
    )
}

fn compared(dir: &Path, a: &[&HeldPool], b: &[&HeldPool]) -> HeldComparison {
    compared_with(dir, a, b, HeldOptions::default()).unwrap_or_else(|e| panic!("{e}"))
}

/// What `compare-held` refuses of a listing of `pool` against one of
/// `changed`.
fn refused(dir: &Path, pool: &HeldPool, changed: &HeldPool) -> String {
    compared_with(dir, &[pool], &[changed], HeldOptions::default()).unwrap_err()
}

#[test]
fn a_listing_compares_equal_to_itself_and_reports_each_difference() {
    let dir = TestDir::new("compare-held");
    let (_, pool) = listed(&dir.path().join("pool"));
    let same = compared(dir.path(), &[&pool], &[&pool]);
    assert!(same.passed(), "{}", same.format_report());
    assert_eq!(
        (
            same.pools,
            same.stages,
            same.simulations,
            same.sessions,
            same.files,
            same.records
        ),
        (1, 3, 6, 3, 19, 3)
    );

    // A column's values that differ.
    let mut changed = pool.clone();
    let file = &mut changed.stages[1].sessions[1].files[0];
    let Some(Content::Plot(plot)) = &mut file.content else {
        panic!("a plot");
    };
    plot.values[1] = vec![0; 32];
    let found = compared(dir.path(), &[&pool], &[&changed]);
    assert!(!found.passed());
    let report = found.format_report();
    assert!(
        report.contains("1_0.raw (rank 0 ANALYSIS seed 1 analysis 0): column 1, voltage of [out] (voltage, V), holds other values"),
        "{report}"
    );
    // The simulation of seed 1 reads it too.
    assert!(
        report.contains("a simulation 1: 1_0.raw: column 1, voltage of [out]"),
        "{report}"
    );

    // A simulation's estimates, a record's problem, and a simulation gone.
    let mut changed = pool.clone();
    changed.stages[0].simulations[2].estimates = vec!["another".to_string()];
    changed.stages[1].sessions[1].records[2].problems = vec!["a problem".to_string()];
    changed.stages[0].simulations.remove(1);
    let report = compared(dir.path(), &[&pool], &[&changed]).format_report();
    assert!(
        report.contains("stage 0: a simulation 1 is gone"),
        "{report}"
    );
    assert!(
        report.contains("stage 0: b simulation 0: ordinary"),
        "{report}"
    );
    assert!(
        report.contains("a simulation 2: its seed's record: a record of counts"),
        "{report}"
    );
    assert!(
        report.contains("the record of seed 2: a record"),
        "{report}"
    );

    // A pool gone.
    let mut other = pool.clone();
    other.label = "//blocks/amp:amp_other_simulations".to_string();
    let report = compared(dir.path(), &[&pool, &other], &[&pool]).format_report();
    assert!(
        report.contains("//blocks/amp:amp_other_simulations: the pool is gone"),
        "{report}"
    );
}

#[test]
fn a_change_of_shared_or_of_rank_is_a_difference() {
    let dir = TestDir::new("compare-held-place");
    let (_, pool) = listed(&dir.path().join("pool"));
    // The member of rank 1's capture, written as if its members shared it:
    // the file, and the read of the simulation that reads it, alike.
    let mut changed = pool.clone();
    let session = &mut changed.stages[0].sessions[0];
    let file = session
        .files
        .iter_mut()
        .find(|f| f.name == "m1_0_op.raw")
        .unwrap();
    let place = file.place.as_option_mut().unwrap();
    place.shared = true;
    place.rank = 0;
    let shared = place.clone();
    let sim = &mut changed.stages[0].simulations[0];
    let read = sim
        .reads
        .iter_mut()
        .find(|r| r.file == "m1_0_op.raw")
        .unwrap();
    read.place = MessageField::some(shared);
    let found = compared(dir.path(), &[&pool], &[&changed]);
    assert!(!found.passed());
    let report = found.format_report();
    assert!(
        report.contains("a simulation 0: it reads 3 files, and 3, of other places"),
        "{report}"
    );
    assert!(report.contains("its file m1_0_op.raw is gone"), "{report}");
    assert!(report.contains("its file m1_0_op.raw is new"), "{report}");

    // The two members' ranks swapped, every entry alike: the session of
    // other members' order, and the simulations of other ranks.
    let swapped = reranked(&pool, None);
    let report = compared(dir.path(), &[&pool], &[&swapped]).format_report();
    assert!(
        report.contains("is gone") && report.contains("is new"),
        "{report}"
    );
    assert!(report.contains("a simulation 0: ordinary"), "{report}");
}

/// `pool` with its first stage's session of two members reordered, each
/// member's own files and reads of the other rank and prefix, and its member
/// `K1` renamed `renamed` where given, as a change of a testbench's name
/// renames it, its deck changed with it.
fn reranked(pool: &HeldPool, renamed: Option<&str>) -> HeldPool {
    let mut after = pool.clone();
    let rename = |key: &str| -> String {
        match renamed {
            Some(name) if key == K1 => name.to_string(),
            _ => key.to_string(),
        }
    };
    let swap = |name: &str| -> String {
        if let Some(rest) = name.strip_prefix("m0_") {
            format!("m1_{rest}")
        } else if let Some(rest) = name.strip_prefix("m1_") {
            format!("m0_{rest}")
        } else {
            name.to_string()
        }
    };
    let session = &mut after.stages[0].sessions[0];
    assert_eq!(session.members, vec![K1.to_string(), K2.to_string()]);
    session.members = vec![K2.to_string(), rename(K1)];
    session.seeds.swap(0, 1);
    if renamed.is_some() {
        session.deck_sha256 = "another deck".to_string();
    }
    session.outputs = session.outputs.iter().map(|o| swap(o)).collect();
    for file in &mut session.files {
        let place = file.place.as_option_mut().unwrap();
        if !place.shared {
            place.rank = 1 - place.rank;
        }
        file.name = swap(&file.name);
    }
    for sim in &mut after.stages[0].simulations {
        if (sim.session_stage, sim.session) != (0, 0) {
            continue;
        }
        sim.rank = 1 - sim.rank;
        sim.key = rename(&sim.key);
        for read in &mut sim.reads {
            let place = read.place.as_option_mut().unwrap();
            if !place.shared {
                place.rank = 1 - place.rank;
            }
            read.file = swap(&read.file);
        }
    }
    after
}

#[test]
fn sessions_pair_by_their_simulations_places_where_asked() {
    let dir = TestDir::new("compare-held-pairing");
    let (_, pool) = listed(&dir.path().join("pool"));
    let by_place = HeldOptions {
        pair_sessions_by_place: true,
    };
    // A member renamed, as 6.3 renames a post-layout testbench, which
    // reorders its session's members and their files' prefixes.
    let renamed = reranked(&pool, Some(K3));
    let strict = compared(dir.path(), &[&pool], &[&renamed]);
    assert!(!strict.passed(), "{}", strict.format_report());
    let paired = compared_with(dir.path(), &[&pool], &[&renamed], by_place).unwrap();
    assert!(paired.passed(), "{}", paired.format_report());
    assert_eq!((paired.renamed, paired.sessions, paired.files), (1, 3, 19));
    let report = paired.format_report();
    assert!(
        report.contains(&format!(
            "renamed: {} stage 0: ordinary member {K1} (rank 0) is {K3} (rank 1)",
            pool.label
        )),
        "{report}"
    );
    // A value that differs is a difference still, at its mapped place, and
    // so is a simulation's seed.
    let mut changed = renamed.clone();
    let file = changed.stages[0].sessions[0]
        .files
        .iter_mut()
        .find(|f| f.name == "m1_0_op.raw")
        .unwrap();
    let Some(Content::Plot(plot)) = &mut file.content else {
        panic!("a plot");
    };
    plot.values[0] = vec![1; 32];
    let found = compared_with(dir.path(), &[&pool], &[&changed], by_place).unwrap();
    let report = found.format_report();
    assert!(
        report.contains("m0_0_op.raw (rank 0 CAPTURE seed 0 analysis 0): column 0"),
        "{report}"
    );
    // A session whose ranks no simulation pairs is no session's pair.
    let mut moved = renamed.clone();
    moved.stages[0].simulations.retain(|s| s.invocation != "b");
    let found = compared_with(dir.path(), &[&pool], &[&moved], by_place).unwrap();
    let report = found.format_report();
    assert!(
        report.contains("pairs with no session that the same simulations name"),
        "{report}"
    );
}

#[test]
fn a_listing_of_duplicates_or_of_entries_without_places_is_refused() {
    let dir = TestDir::new("compare-held-duplicates");
    let (_, pool) = listed(&dir.path().join("pool"));
    let cases: Vec<Mutation> = vec![
        (
            "two simulations at a simulation 0's place",
            Box::new(|p: &mut HeldPool| {
                let sim = p.stages[0].simulations[0].clone();
                p.stages[0].simulations.push(sim);
            }),
        ),
        (
            "two ordinary sessions of",
            Box::new(|p: &mut HeldPool| {
                let session = p.stages[0].sessions[0].clone();
                p.stages[0].sessions.push(session);
            }),
        ),
        (
            "its file m0_0_0.raw has no place",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].sessions[0].files[0].place = MessageField::default();
            }),
        ),
        (
            "two files at rank 0 ANALYSIS seed 0 analysis 0",
            Box::new(|p: &mut HeldPool| {
                let place = p.stages[0].sessions[0].files[0].place.clone();
                p.stages[0].sessions[0].files[1].place = place;
            }),
        ),
        (
            "two files named m0_0_0.raw",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].sessions[0].files[1].name = "m0_0_0.raw".to_string();
            }),
        ),
        (
            "is of no known kind",
            Box::new(|p: &mut HeldPool| {
                let place = p.stages[0].sessions[0].files[0]
                    .place
                    .as_option_mut()
                    .unwrap();
                place.kind = EnumValue::from(HeldKind::HELD_KIND_UNSPECIFIED);
            }),
        ),
        (
            "is of no known kind",
            Box::new(|p: &mut HeldPool| {
                let place = p.stages[0].sessions[0].files[0]
                    .place
                    .as_option_mut()
                    .unwrap();
                place.kind = EnumValue::Unknown(42);
            }),
        ),
        (
            "it reads twice at",
            Box::new(|p: &mut HeldPool| {
                let read = p.stages[0].simulations[0].reads[0].clone();
                p.stages[0].simulations[0].reads.push(read);
            }),
        ),
        (
            "its read m1_0_0.raw has no place",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].simulations[0].reads[0].place = MessageField::default();
            }),
        ),
        (
            "two records at",
            Box::new(|p: &mut HeldPool| {
                let record = p.stages[1].sessions[1].records[1].clone();
                p.stages[1].sessions[1].records.push(record);
            }),
        ),
        (
            "a record has no place",
            Box::new(|p: &mut HeldPool| {
                p.stages[1].sessions[1].records[1].place = MessageField::default();
            }),
        ),
    ];
    for (words, mutate) in cases {
        let mut changed = pool.clone();
        mutate(&mut changed);
        let refused = refused(dir.path(), &pool, &changed);
        assert!(refused.starts_with("after: "), "{words}: {refused}");
        assert!(refused.contains(words), "{words}: {refused}");
    }
}

#[test]
fn stages_out_of_their_numbers_an_unknown_kind_or_no_stage_are_refused() {
    let dir = TestDir::new("compare-held-stages");
    let (_, pool) = listed(&dir.path().join("pool"));
    let cases: Vec<Mutation> = vec![
        (
            "its stage at 1 is numbered Some(2)",
            Box::new(|p: &mut HeldPool| p.stages[1].stage = Some(2)),
        ),
        (
            "its stage at 1 is numbered Some(0)",
            Box::new(|p: &mut HeldPool| p.stages[1].stage = Some(0)),
        ),
        (
            "its stage at 2 is numbered None",
            Box::new(|p: &mut HeldPool| p.stages[2].stage = None),
        ),
        (
            "its stage at 0 is numbered Some(1)",
            Box::new(|p: &mut HeldPool| {
                p.stages.remove(0);
            }),
        ),
        (
            "a pool of no stage",
            Box::new(|p: &mut HeldPool| p.stages.clear()),
        ),
        (
            "missing or unspecified pool kind",
            Box::new(|p: &mut HeldPool| {
                p.kind = EnumValue::from(PoolKind::POOL_KIND_UNSPECIFIED);
            }),
        ),
        (
            "unknown pool kind enum value 9",
            Box::new(|p: &mut HeldPool| p.kind = EnumValue::Unknown(9)),
        ),
    ];
    for (words, mutate) in cases {
        let mut changed = pool.clone();
        mutate(&mut changed);
        let refused = refused(dir.path(), &pool, &changed);
        assert!(refused.contains(words), "{words}: {refused}");
    }
}

/// The first session's first plot of `p`.
fn plot(p: &mut HeldPool) -> &mut HeldPlot {
    match &mut p.stages[0].sessions[0].files[0].content {
        Some(Content::Plot(plot)) => plot,
        _ => panic!("a plot"),
    }
}

/// The first session's first listing of `p`.
fn devices(p: &mut HeldPool) -> &mut HeldDevices {
    match &mut p.stages[0].sessions[0].files[2].content {
        Some(Content::Devices(devices)) => devices,
        _ => panic!("a listing"),
    }
}

#[test]
fn indices_lengths_and_roles_that_dont_agree_are_refused() {
    let dir = TestDir::new("compare-held-indices");
    let (_, pool) = listed(&dir.path().join("pool"));
    let cases: Vec<Mutation> = vec![
        (
            "names table 9, of 3",
            Box::new(|p: &mut HeldPool| plot(p).table = 9),
        ),
        (
            "holds 2 columns' values, where its table has 3 columns",
            Box::new(|p: &mut HeldPool| {
                plot(p).values.pop();
            }),
        ),
        (
            "is a plot of role \"dc\", and its table of \"op\"",
            Box::new(|p: &mut HeldPool| plot(p).role = "dc".to_string()),
        ),
        (
            "holds 2 devices' values, of 3 devices",
            Box::new(|p: &mut HeldPool| {
                devices(p).values.pop();
            }),
        ),
        (
            "names device 7, of 3",
            Box::new(|p: &mut HeldPool| devices(p).devices[0] = 7),
        ),
        (
            "holds no content of its kind",
            Box::new(|p: &mut HeldPool| p.stages[0].sessions[0].files[0].content = None),
        ),
    ];
    for (words, mutate) in cases {
        let mut changed = pool.clone();
        mutate(&mut changed);
        let refused = refused(dir.path(), &pool, &changed);
        assert!(refused.contains(words), "{words}: {refused}");
    }
}

#[test]
fn a_simulation_whose_session_isnt_its_own_is_refused() {
    let dir = TestDir::new("compare-held-linkage");
    let (_, pool) = listed(&dir.path().join("pool"));
    let cases: Vec<Mutation> = vec![
        (
            "its session is of the set ordinary, it of mismatch",
            Box::new(|p: &mut HeldPool| p.stages[0].simulations[0].set = "mismatch".to_string()),
        ),
        (
            "its session holds Some(",
            Box::new(|p: &mut HeldPool| p.stages[0].simulations[0].key = K3.to_string()),
        ),
        (
            "its session is of a later stage, 1",
            Box::new(|p: &mut HeldPool| p.stages[0].simulations[0].session_stage = 1),
        ),
        (
            "isn't in its listing",
            Box::new(|p: &mut HeldPool| p.stages[0].simulations[0].session = 5),
        ),
        (
            "which its session lacks",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].simulations[0].reads[0].file = "m1_9_0.raw".to_string();
            }),
        ),
        (
            "not of its seed",
            Box::new(|p: &mut HeldPool| p.stages[0].simulations[0].seed = 7),
        ),
    ];
    for (words, mutate) in cases {
        let mut changed = pool.clone();
        mutate(&mut changed);
        let refused = refused(dir.path(), &pool, &changed);
        assert!(refused.contains(words), "{words}: {refused}");
    }
}

/// A varint of `value`.
fn varint(value: u64) -> Vec<u8> {
    wide_varint(u128::from(value))
}

/// A varint of `value`, which may be past 64 bits.
fn wide_varint(mut value: u128) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

/// What reading the listing of `bytes` to its end refuses.
fn read_refused(dir: &Path, bytes: &[u8]) -> String {
    let path = dir.join("raw.binpb");
    std::fs::write(&path, bytes).unwrap();
    let mut reader = HeldReader::open(&path).unwrap();
    loop {
        match reader.next_pool() {
            Ok(Some(_)) => continue,
            Ok(None) => panic!("the listing reads"),
            Err(words) => return words,
        }
    }
}

#[test]
fn a_listing_that_isnt_one_is_refused_as_it_is_read() {
    let dir = TestDir::new("compare-held-reader");
    let (_, pool) = listed(&dir.path().join("pool"));
    let entry = |pool: &HeldPool| -> Vec<u8> {
        let body = pool.encode_to_vec();
        let mut out = vec![0x12];
        out.extend(varint(body.len() as u64));
        out.extend(body);
        out
    };
    let mut bytes = vec![0x08];
    bytes.extend(varint(1 << 33));
    assert!(read_refused(dir.path(), &bytes).contains("a format of 8589934592"));
    assert!(
        read_refused(dir.path(), &[0x08, 1, 0x08, 1])
            .contains("a format after its format or its pools")
    );
    let mut late = vec![0x08, 1];
    late.extend(entry(&pool));
    late.extend([0x08, 1]);
    assert!(read_refused(dir.path(), &late).contains("a format after its format or its pools"));
    assert!(read_refused(dir.path(), &entry(&pool)).contains("a pool before its format"));
    let mut huge = vec![0x08, 1, 0x12];
    huge.extend(varint(1 << 40));
    assert!(
        read_refused(dir.path(), &huge).contains("a pool of 1099511627776 bytes, where 0 are left")
    );
    let mut unlabelled = pool.clone();
    unlabelled.label = String::new();
    let mut bytes = vec![0x08, 1];
    bytes.extend(entry(&unlabelled));
    assert!(read_refused(dir.path(), &bytes).contains("a pool without a label"));
    assert!(read_refused(dir.path(), &[]).contains("no format"));
    // An unknown field of a message deep in a pool.
    let mut unknown = pool.clone();
    let seeds = &mut unknown.stages[0].sessions[0].seeds[0];
    let mut encoded = seeds.encode_to_vec();
    encoded.extend([0x78, 1]);
    *seeds = build_decode::decode::<HeldSeeds>(&encoded).unwrap();
    let mut bytes = vec![0x08, 1];
    bytes.extend(entry(&unknown));
    assert!(
        read_refused(dir.path(), &bytes).contains("has 1 unknown field(s)"),
        "{}",
        read_refused(dir.path(), &bytes)
    );
}

#[test]
fn compare_held_refuses_listings_of_another_format_or_of_no_pool() {
    let dir = TestDir::new("compare-held-format");
    let (_, pool) = listed(&dir.path().join("pool"));
    let one = dir.path().join("one.binpb");
    write_listing(&one, &[&pool]);
    let listed_in = |name: &str, format: u32| {
        let path = dir.path().join(name);
        let mut writer = HeldWriter::create(&path, format).unwrap();
        writer.pool(&pool).unwrap();
        writer.finish().unwrap();
        path
    };
    let other = listed_in("other.binpb", HELD_FORMAT + 1);
    let before = listed_in("before.binpb", HELD_FORMAT_BEFORE);
    // A listing that a failure cut short is no file of its name.
    let cut = dir.path().join("cut.binpb");
    let mut writer = HeldWriter::create(&cut, HELD_FORMAT).unwrap();
    writer.pool(&pool).unwrap();
    drop(writer);
    assert!(!cut.exists());
    let options = HeldOptions::default();
    let refused = compare_held(
        &mut HeldReader::open(&one).unwrap(),
        &mut HeldReader::open(&other).unwrap(),
        options,
    )
    .unwrap_err();
    assert!(refused.contains("two listings of format 2"), "{refused}");
    // A listing of the format before step 6 compares with one of step 6's,
    // before it, and not after it.
    let across = compare_held(
        &mut HeldReader::open(&before).unwrap(),
        &mut HeldReader::open(&one).unwrap(),
        options,
    )
    .unwrap();
    assert!(across.passed(), "{}", across.format_report());
    assert!(
        compare_held(
            &mut HeldReader::open(&one).unwrap(),
            &mut HeldReader::open(&before).unwrap(),
            options,
        )
        .unwrap_err()
        .contains("not of Some(2) and Some(1)")
    );
    let empty = dir.path().join("empty.binpb");
    write_listing(&empty, &[]);
    let refused = compare_held(
        &mut HeldReader::open(&one).unwrap(),
        &mut HeldReader::open(&empty).unwrap(),
        options,
    )
    .unwrap_err();
    assert_eq!(refused, "a listing holds no pool");
    // Pools out of their labels' order.
    let mut later = pool.clone();
    later.label = "//a:a".to_string();
    let unordered = dir.path().join("unordered.binpb");
    write_listing(&unordered, &[&pool, &later]);
    let mut reader = HeldReader::open(&unordered).unwrap();
    assert!(reader.next_pool().unwrap().is_some());
    assert!(
        reader
            .next_pool()
            .unwrap_err()
            .contains("out of its labels' order")
    );
}

#[test]
fn a_member_twice_or_without_a_key_is_refused_even_by_place() {
    let dir = TestDir::new("compare-held-members");
    let (_, pool) = listed(&dir.path().join("pool"));
    let by_place = HeldOptions {
        pair_sessions_by_place: true,
    };
    let cases: Vec<Mutation> = vec![
        (
            "of the member 1111",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].sessions[0].members = vec![K1.to_string(), K1.to_string()];
            }),
        ),
        (
            "session 1 simulates the ordinary member 1111",
            Box::new(|p: &mut HeldPool| {
                let mut other = p.stages[0].sessions[0].clone();
                other.members = vec![K1.to_string(), K3.to_string()];
                p.stages[0].sessions.push(other);
            }),
        ),
        (
            "which session 0 of stage 0 simulates too",
            Box::new(|p: &mut HeldPool| {
                p.stages[1].sessions[0].members = vec![K1.to_string()];
            }),
        ),
        (
            "of a member without a key",
            Box::new(|p: &mut HeldPool| {
                p.stages[0].sessions[0].members[0] = String::new();
            }),
        ),
    ];
    for (words, mutate) in cases {
        let mut changed = pool.clone();
        mutate(&mut changed);
        for options in [HeldOptions::default(), by_place] {
            let refused = compared_with(dir.path(), &[&pool], &[&changed], options).unwrap_err();
            assert!(refused.starts_with("after: "), "{words}: {refused}");
            assert!(refused.contains(words), "{words}: {refused}");
        }
    }
}

#[test]
fn a_sessions_files_are_its_outputs_in_order() {
    let dir = TestDir::new("compare-held-outputs");
    let (_, pool) = listed(&dir.path().join("pool"));
    for mutate in [
        Box::new(|p: &mut HeldPool| p.stages[0].sessions[0].outputs.clear())
            as Box<dyn Fn(&mut HeldPool)>,
        Box::new(|p: &mut HeldPool| p.stages[0].sessions[0].outputs.swap(0, 1)),
    ] {
        let mut changed = pool.clone();
        mutate(&mut changed);
        let refused = compared_with(
            dir.path(),
            &[&pool],
            &[&changed],
            HeldOptions {
                pair_sessions_by_place: true,
            },
        )
        .unwrap_err();
        assert!(refused.contains("its outputs are"), "{refused}");
    }
}

#[test]
fn a_difference_says_what_differs_once() {
    let dir = TestDir::new("compare-held-words");
    let (_, pool) = listed(&dir.path().join("pool"));
    // A device of another class alone.
    let mut changed = pool.clone();
    changed.devices[0].device_class = "other".to_string();
    let report = compared(dir.path(), &[&pool], &[&changed]).format_report();
    assert!(
        report.contains("of class mosfet") && report.contains("of class other"),
        "{report}"
    );
    // A whole netlist's record gone.
    let mut changed = pool.clone();
    changed.stages[1].sessions[1].records.remove(0);
    let report = compared(dir.path(), &[&pool], &[&changed]).format_report();
    assert!(
        report.contains("the whole netlist's record is gone"),
        "{report}"
    );
    assert!(!report.contains("of seed 0"), "{report}");
    // An after-side session of a member that no simulation names, reported
    // once.
    let mut orphan = reranked(&pool, Some(K3));
    orphan.stages[0]
        .simulations
        .retain(|s| (s.invocation.as_str(), s.position) != ("a", 0));
    let found = compared_with(
        dir.path(),
        &[&pool],
        &[&orphan],
        HeldOptions {
            pair_sessions_by_place: true,
        },
    )
    .unwrap();
    let report = found.format_report();
    let named = format!("session of {K2} {K3}");
    assert_eq!(
        report.lines().filter(|line| line.contains(&named)).count(),
        1,
        "{report}"
    );
}

#[test]
fn a_varint_past_64_bits_is_refused() {
    let dir = TestDir::new("compare-held-varint");
    // A format of 2^64 + 1, which ten bytes would hold as 1.
    let mut bytes = vec![0x08];
    bytes.extend(wide_varint((1u128 << 64) + 1));
    assert!(read_refused(dir.path(), &bytes).contains("a varint past 64 bits"));
    // A field's key of 2^64 + 8, which ten bytes would hold as 8.
    let mut bytes = wide_varint((1u128 << 64) + 8);
    bytes.push(1);
    assert!(read_refused(dir.path(), &bytes).contains("a varint past 64 bits"));
}
