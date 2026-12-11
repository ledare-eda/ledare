// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The record of a session's analyses that failed (record.rs;
//! proposals/looks.md, "What the solve program writes"): ngspice's
//! statements bound to the request's sequence, an abort's diagnostics
//! bounded to it and its output commands, of what the pinned ngspice 47
//! printed of each kind of abort (fixtures below, as it ran the decks of
//! step 12's merge request); what follows an abort in a reading of the
//! circuit; and, with a stand-in for ngspice, each plot of a failed analysis
//! written and marked, the record in the session's result, and what still
//! fails the session.

use super::*;

use session_buffa_proto::ledare::sim::FailedAnalysis;
use session_buffa_proto::ledare::sim::failed_analysis::Fate;
use waveforms_write::{ABORTED as MARK_ABORTED, FAILED_AFTER};

use crate::record::{
    Marked, NOTHING_WRITTEN, RECORDABLE, Ran, UNFINISHED_EXIT, bind, recorded, unrecorded,
};

/// What the pinned ngspice printed on its error stream of an operating
/// point that it didn't find, as of a merged session's member, a circuit
/// whose behavioural source has no DC solution, and of its write, which
/// found no vector to write and opened no file.
const OP_ABORTED: &str = "ledare-status: op started\n\
    Note: Starting dynamic gmin stepping\n\
    Warning: Dynamic gmin stepping failed\n\
    Note: Starting true gmin stepping\n\
    Warning: True gmin stepping failed\n\
    Note: Starting source stepping\n\
    Warning: source stepping failed\n\
    \n\
    Error: The operating point could not be simulated successfully.\n\
    \x20   Any of the following steps may fail.!\n\
    \n\
    doAnalyses: iteration limit reached\n\
    \n\
    op simulation(s) aborted\n\
    ledare-status: op aborted 103\n\
    Warning from checkvalid: vector a is not available or has zero length.\n\
    Error during 'write': no writable vector found.\n\
    ledare-status: end\n";

/// What ngspice said of `OP_ABORTED`'s analysis, in its order.
const OP_SAID: &str = "Warning: Dynamic gmin stepping failed\n\
    Warning: True gmin stepping failed\n\
    Warning: source stepping failed\n\
    Error: The operating point could not be simulated successfully.\n\
    doAnalyses: iteration limit reached\n\
    op simulation(s) aborted";

/// The words of `OP_ABORTED` that the record keeps: its error first.
const OP_WORDS: &str = "Error: The operating point could not be simulated successfully.\n\
    Warning: Dynamic gmin stepping failed\n\
    Warning: True gmin stepping failed\n\
    Warning: source stepping failed\n\
    doAnalyses: iteration limit reached\n\
    op simulation(s) aborted";

/// What the pinned ngspice printed of an operating point whose BSIM4 device
/// has an effective channel length that isn't positive, which its setup
/// refuses (E_BADPARM, 7), and of its write, of the constants' plot.
const BADPARM_ABORTED: &str = "ledare-status: op started\n\
    Fatal error: BSIM4v5: mosfet nm, model m1: Effective channel length <= 0\n\
    doAnalyses: no such parameter on this device or parameter is missing\n\
    \n\
    op simulation(s) aborted\n\
    ledare-status: op aborted 7\n\
    ledare-status: write ./0_0.raw\n\
    ledare-status: end\n";

/// What the pinned ngspice printed of an operating point of a deck that
/// saves a vector that the circuit hasn't (E_NOTFOUND, 14).
const NOTFOUND_ABORTED: &str = "ledare-status: op started\n\
    Error: no data saved for D.C. Operating point analysis; analysis not run\n\
    doAnalyses: not found\n\
    \n\
    op simulation(s) aborted\n\
    ledare-status: op aborted 14\n\
    ledare-status: write ./0_0.raw\n\
    ledare-status: end\n";

/// What the pinned ngspice printed of a transient whose step fell too
/// small, and of its write of the plot cut short.
const TRAN_ABORTED: &str = "ledare-status: tran started\n\
    doAnalyses: TRAN:  Timestep too small; time = 5e-07, timestep = 1.25e-21: trouble with node \"b\"\n\
    \n\
    \n\
    tran simulation(s) aborted\n\
    ledare-status: tran aborted 106\n\
    ledare-status: write ./0_0.raw\n\
    ledare-status: end\n";

/// The words of `TRAN_ABORTED` that the record keeps.
const TRAN_WORDS: &str = "doAnalyses: TRAN:  Timestep too small; time = 5e-07, timestep = \
    1.25e-21: trouble with node \"b\"\ntran simulation(s) aborted";

/// What the pinned ngspice printed of a noise analysis whose operating point
/// it didn't find, and of its two writes, each of the constants' plot, as
/// neither `setplot` found a plot of the analysis's.
const NOISE_ABORTED: &str = "ledare-status: noise started\n\
    Warning: source stepping failed\n\
    \n\
    Error: The operating point could not be simulated successfully.\n\
    \x20   Any of the following steps may fail.!\n\
    \n\
    \n\
    Error: NOISE operating point failed -\n\
    doAnalyses: iteration limit reached\n\
    \n\
    noise simulation(s) aborted\n\
    ledare-status: noise aborted 103\n\
    Warning: No previous plot is available. Plot remains unchanged (const).\n\
    ledare-status: write ./0_0.raw\n\
    Warning: No next plot is available. Plot remains unchanged (const).\n\
    ledare-status: write ./0_0_noise.raw\n\
    ledare-status: end\n";

/// An analysis of `command` of `plots`, outputs by their positions, of
/// `reading`, of member `member` and seed `seed`.
fn analysis(command: &str, plots: &[u32], member: u32, seed: u32, reading: u32) -> Analysis {
    Analysis {
        command: command.to_string(),
        member,
        seed,
        reading,
        plots: plots.to_vec(),
        ..Default::default()
    }
}

/// A capture of its plot `plot`, of `reading`, after `follows` analyses.
fn capture(plot: u32, member: u32, seed: u32, reading: u32, follows: u32) -> Capture {
    Capture {
        member,
        seed,
        reading,
        plot,
        follows,
        ..Default::default()
    }
}

use request_rust_proto::ledare::toolbox::ngspice::{Analysis, Capture};

/// A request of `outputs`, each a plot of the role and prefix that its name
/// gives, and of the sequence `analyses` and `captures`, each role its own
/// table of `v(out)` and its sweep.
fn sequence_of(
    outputs: &[(&str, &str, &str)],
    analyses: Vec<Analysis>,
    captures: Vec<Capture>,
) -> SessionRequest {
    let mut roles: Vec<String> = Vec::new();
    let mut tables = Vec::new();
    let mut found = Vec::new();
    for (name, prefix, role) in outputs {
        let table = match roles.iter().position(|known| known == role) {
            Some(at) => at,
            None => {
                roles.push(role.to_string());
                tables.push(match *role {
                    "tran" => table_of(["time", "v(out)"]),
                    "ac" | "noise" => table_of(["frequency", "v(out)"]),
                    _ => table_of(["v(out)"]),
                });
                roles.len() - 1
            }
        };
        found.push(Output {
            table: u32::try_from(table).unwrap(),
            ..plot_output(name, prefix, role)
        });
    }
    SessionRequest {
        deck: "* deck\n".to_string(),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs: found,
        tables,
        analyses,
        captures,
        ..Default::default()
    }
}

#[test]
fn an_operating_point_that_isnt_found_is_bound_and_its_diagnostics_are_its_own() {
    let request = sequence_of(
        &[("0_0.raw", "operating point", "op")],
        vec![analysis("op", &[0], 0, 0, 0)],
        Vec::new(),
    );
    let bound = bind(OP_ABORTED, &request).unwrap();
    assert_eq!(
        bound.analyses,
        vec![Ran {
            aborted: true,
            error: Some(103),
            wrote: Vec::new(),
            nothing: 1,
            said: OP_SAID.lines().collect(),
        }]
    );
    assert!(bound.analyses[0].recordable());
    assert_eq!(unrecorded(&request, &bound), None);
    // What ngspice said from its start to its outcome is the abort's own,
    // and its words of a write that found nothing to write; not the
    // write's warning, nor the end.
    let own: Vec<usize> = (0..bound.own.len()).filter(|at| bound.own[*at]).collect();
    let lines: Vec<&str> = OP_ABORTED.lines().collect();
    let outcome = lines
        .iter()
        .position(|line| *line == "ledare-status: op aborted 103")
        .unwrap();
    let nothing = lines
        .iter()
        .position(|line| *line == NOTHING_WRITTEN)
        .unwrap();
    assert_eq!(
        own,
        (0..=outcome).chain([nothing]).collect::<Vec<_>>(),
        "{lines:?}"
    );
    let record = recorded(&request, &bound, "the log");
    assert_eq!(
        record.marked,
        vec![Some(Marked {
            mark: MARK_ABORTED,
            stated: false,
            nothing: true,
        })]
    );
    assert_eq!(
        record.failed,
        vec![FailedAnalysis {
            plots: vec!["0_0.arrow".to_string()],
            fate: Fate::ABORTED.into(),
            words: OP_WORDS.to_string(),
            log: "the log".to_string(),
            ..Default::default()
        }]
    );
}

#[test]
fn an_abort_of_an_error_that_isnt_the_solves_is_no_record_and_says_ngspices_words_first() {
    // The solve's failures at its condition alone are recorded: a singular
    // matrix, an iteration limit and a time step too small.
    assert_eq!(
        RECORDABLE,
        [(102, "E_SINGULAR"), (103, "E_ITERLIM"), (106, "E_TIMESTEP")]
    );
    let request = sequence_of(
        &[("0_0.raw", "operating point", "op")],
        vec![analysis("op", &[0], 0, 0, 0)],
        Vec::new(),
    );
    let tail = "\nngspice aborted the request's analysis 0, its op, of";
    let set = ", which isn't a failure of the solve at its condition (E_SINGULAR, 102; \
               E_ITERLIM, 103; E_TIMESTEP, 106), so the session fails";
    for (errors, why) in [
        (
            BADPARM_ABORTED.to_string(),
            format!(
                "Fatal error: BSIM4v5: mosfet nm, model m1: Effective channel length <= 0\n\
                 doAnalyses: no such parameter on this device or parameter is missing\n\
                 op simulation(s) aborted{tail} its error 7{set}"
            ),
        ),
        (
            NOTFOUND_ABORTED.to_string(),
            format!(
                "Error: no data saved for D.C. Operating point analysis; analysis not run\n\
                 doAnalyses: not found\nop simulation(s) aborted{tail} its error 14{set}"
            ),
        ),
        // An abort that ngspice states no error of, as an ngspice without
        // the patch's error would.
        (
            OP_ABORTED.replace("op aborted 103", "op aborted"),
            format!("{OP_WORDS}{tail} no error that it states{set}"),
        ),
        // Of an error that the command failed of before it ran the
        // analysis.
        (
            OP_ABORTED.replace("op aborted 103", "op aborted 0"),
            format!("{OP_WORDS}{tail} its error 0{set}"),
        ),
    ] {
        let bound = bind(&errors, &request).unwrap();
        assert!(!bound.analyses[0].recordable());
        // None of what ngspice said is an abort's own.
        assert!(bound.own.iter().all(|own| !own));
        assert_eq!(unrecorded(&request, &bound), Some(why));
    }
    // Statements of an abort's error that ngspice doesn't write are none.
    for line in [
        "ledare-status: op aborted 103 ",
        "ledare-status: op aborted +103",
        "ledare-status: op aborted 0103",
        "ledare-status: op aborted x",
        "ledare-status: op completed 103",
    ] {
        assert_eq!(crate::stated(line), None, "{line}");
    }
}

#[test]
fn what_follows_an_abort_in_its_reading_is_recorded_after_it_and_a_later_seed_stands() {
    // A merged session of two members at seeds 1, 2 and 3, each seed a
    // reading of its own: at seed 2, member 0's transient aborts, so that
    // member 1's, which completes, and both members' captures of that seed
    // follow it; member 0's capture comes after its abort. Seeds 1 and 3
    // stand.
    let mut outputs: Vec<(String, &str, &str)> = Vec::new();
    let mut analyses = Vec::new();
    let mut captures = Vec::new();
    let mut errors = String::new();
    for (reading, seed) in [1u32, 2, 3].into_iter().enumerate() {
        let reading = u32::try_from(reading).unwrap() + 1;
        for member in 0..2u32 {
            let plot = u32::try_from(outputs.len()).unwrap();
            outputs.push((format!("m{member}_{seed}_0.raw"), "transient", "tran"));
            outputs.push((
                format!("m{member}_{seed}_op.raw"),
                "operating point",
                "capture",
            ));
            analyses.push(analysis("tran", &[plot], member, seed, reading));
            let follows = u32::try_from(analyses.len()).unwrap();
            captures.push(capture(plot + 1, member, seed, reading, follows));
            let name = &outputs[plot as usize].0;
            if seed == 2 && member == 0 {
                errors.push_str(&TRAN_ABORTED.replace("0_0.raw", name));
            } else {
                errors.push_str(&format!(
                    "ledare-status: tran started\nledare-status: tran completed\n\
                     ledare-status: write ./{name}\nledare-status: end\n"
                ));
            }
            errors.push_str(&format!(
                "ledare-status: write ./{}\n",
                outputs[plot as usize + 1].0
            ));
        }
    }
    let named: Vec<(&str, &str, &str)> = outputs
        .iter()
        .map(|(name, prefix, role)| (name.as_str(), *prefix, *role))
        .collect();
    let request = sequence_of(&named, analyses, captures);
    let bound = bind(&errors, &request).unwrap();
    let record = recorded(&request, &bound, "");
    let fates: Vec<(Vec<String>, Fate, Vec<String>)> = record
        .failed
        .iter()
        .map(|failed| {
            (
                failed.plots.clone(),
                failed.fate.as_known().unwrap(),
                failed.abort.clone(),
            )
        })
        .collect();
    let abort = vec!["m0_2_0.arrow".to_string()];
    assert_eq!(
        fates,
        vec![
            (abort.clone(), Fate::ABORTED, Vec::new()),
            (
                vec!["m0_2_op.arrow".to_string()],
                Fate::AFTER,
                abort.clone()
            ),
            (vec!["m1_2_0.arrow".to_string()], Fate::AFTER, abort.clone()),
            (
                vec!["m1_2_op.arrow".to_string()],
                Fate::AFTER,
                abort.clone()
            ),
        ]
    );
    // Each that followed it gives the abort's words.
    assert!(
        record
            .failed
            .iter()
            .all(|failed| failed.words == TRAN_WORDS)
    );
    let marked: Vec<(&str, Option<&str>)> = request
        .outputs
        .iter()
        .zip(&record.marked)
        .map(|(output, marked)| (output.name.as_str(), marked.map(|found| found.mark)))
        .collect();
    assert_eq!(
        marked,
        vec![
            ("m0_1_0.raw", None),
            ("m0_1_op.raw", None),
            ("m1_1_0.raw", None),
            ("m1_1_op.raw", None),
            ("m0_2_0.raw", Some(MARK_ABORTED)),
            ("m0_2_op.raw", Some(FAILED_AFTER)),
            ("m1_2_0.raw", Some(FAILED_AFTER)),
            ("m1_2_op.raw", Some(FAILED_AFTER)),
            ("m0_3_0.raw", None),
            ("m0_3_op.raw", None),
            ("m1_3_0.raw", None),
            ("m1_3_op.raw", None),
        ]
    );
    // A later abort in the reading follows the first too, in the first's
    // words, and its own diagnostics are its own.
    let later = errors.replacen(
        "ledare-status: tran started\nledare-status: tran completed\n\
         ledare-status: write ./m1_2_0.raw\n",
        &TRAN_ABORTED
            .replace("0_0.raw", "m1_2_0.raw")
            .replace("ledare-status: end\n", ""),
        1,
    );
    let bound = bind(&later, &request).unwrap();
    assert!(bound.analyses[3].aborted);
    let record = recorded(&request, &bound, "");
    assert_eq!(record.failed[2].plots, ["m1_2_0.arrow"]);
    assert_eq!(record.failed[2].fate.as_known(), Some(Fate::AFTER));
    assert_eq!(record.failed[2].abort, abort);
}

#[test]
fn statements_that_dont_agree_with_the_sequence_are_refused() {
    let request = sequence_of(
        &[
            ("0_0.raw", "operating point", "op"),
            ("0_1.raw", "ac analysis", "ac"),
        ],
        vec![analysis("op", &[0], 0, 0, 0), analysis("ac", &[1], 0, 0, 0)],
        Vec::new(),
    );
    let op = "ledare-status: op started\nledare-status: op completed\n\
              ledare-status: write ./0_0.raw\nledare-status: end\n";
    let ac = "ledare-status: ac started\nledare-status: ac completed\n\
              ledare-status: write ./0_1.raw\nledare-status: end\n";
    assert!(bind(&format!("{op}{ac}"), &request).is_ok());
    for (errors, why) in [
        (
            op.to_string(),
            "ngspice ran 1 of the request's 2 analyses".to_string(),
        ),
        (
            format!("{op}{ac}{op}"),
            "ngspice started op after the request's 2 analyses".to_string(),
        ),
        (
            format!("{op}{}", ac.replace("ac ", "tran ")),
            "ngspice started tran where the request's analysis 1, its ac runs".to_string(),
        ),
        (
            format!("{op}{}", ac.replace("0_1.raw", "0_0.raw")),
            "ngspice wrote 0_0.raw within the output commands of the request's analysis 1, its \
             ac, which isn't one of its plots"
                .to_string(),
        ),
        (
            format!("{op}ledare-status: write ./0_1.raw\n{ac}"),
            "ngspice wrote 0_1.raw after the output commands of every analysis before it ended, \
             and it isn't a capture's plot"
                .to_string(),
        ),
        (
            format!("ledare-status: end\n{op}{ac}"),
            "ngspice ended the output commands of no analysis".to_string(),
        ),
        (
            format!("{op}{}", ac.replace("ledare-status: end\n", "")),
            "the output commands of the request's analysis 1, its ac don't end".to_string(),
        ),
        (
            format!("{}{ac}", op.replace("ledare-status: end\n", "")),
            "ngspice stated \"ledare-status: ac started\" within the request's analysis 0, its \
             op, before the end of its output commands"
                .to_string(),
        ),
    ] {
        assert_eq!(bind(&errors, &request), Err(why.clone()), "{why}");
    }
}

/// A transient's raw plot of `time` and `v(out)`, of `points` points, of
/// `name`.
fn transient(name: &str, points: usize) -> Vec<u8> {
    let mut raw = format!(
        "Title: * a bench\nPlotname: {name}\nFlags: real\nNo. Variables: 2\n\
         No. Points: {points}\nVariables:\n\t0\ttime\ttime\n\t1\tv(out)\tvoltage\nBinary:\n"
    )
    .into_bytes();
    for point in 0..points {
        raw.extend_from_slice(&(point as f64 * 1e-9).to_le_bytes());
        raw.extend_from_slice(&(0.5 + point as f64).to_le_bytes());
    }
    raw
}

/// The constants' plot that ngspice's `write` writes where no analysis's
/// plot exists, of two of its vectors.
fn constants() -> Vec<u8> {
    let mut raw = b"Title: Constant values\nPlotname: constants\nFlags: complex\n\
                    No. Variables: 2\nNo. Points: 1\nVariables:\n\t0\tyes\tnotype\n\
                    \t1\tfalse\tnotype\nBinary:\n"
        .to_vec();
    for value in [1.0f64, 0.0, 0.0, 0.0] {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    raw
}

/// A run of `request` by a stand-in for ngspice that writes `plots`, each
/// its name and its raw bytes, prints `errors` on its error stream and
/// exits `status`: what the kernel gives, and the session's directory.
fn ran(
    name: &str,
    request: &SessionRequest,
    plots: &[(&str, Vec<u8>)],
    errors: &str,
    status: i32,
) -> (Result<(), Error>, PathBuf) {
    let (directory, ngspice) = stand_in(
        name,
        "#!/bin/sh\nfor plot in \"$WHERE\"/plots/*; do\n\
         if [ -e \"$plot\" ]; then cp \"$plot\" .; fi\ndone\n\
         cat \"$WHERE/errors\" >&2\nexit \"$(cat \"$WHERE/status\")\"\n",
    );
    fs::create_dir(directory.join("plots")).unwrap();
    for (plot, data) in plots {
        fs::write(directory.join("plots").join(plot), data).unwrap();
    }
    fs::write(directory.join("errors"), errors).unwrap();
    fs::write(directory.join("status"), status.to_string()).unwrap();
    let solver = Solver {
        ngspice,
        environment: vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("WHERE".into(), directory.clone().into()),
        ],
        deadline: Some(60),
    };
    let session = directory.join("session");
    let results: Vec<&str> = request.outputs.iter().filter_map(plot_file).collect();
    let files = files_in(&session, &results);
    (executed(request, &directory, &solver, &files), session)
}

/// The plot in `path`, as stored, marked or not.
fn stored(path: &Path) -> waveforms_read::Waveforms {
    // SAFETY: the test's own file, which nothing modifies.
    unsafe { waveforms_read::Waveforms::open_as_stored(path) }.unwrap()
}

#[test]
fn a_last_abort_is_recorded_its_plot_cut_short_and_ngspice_exiting_1_is_its() {
    // A transient alone, which aborts: ngspice writes its plot of the
    // points that it stored and exits 1, after its words of a batch that ran
    // nothing; the session is published, the plot marked, and the abort
    // recorded.
    let request = sequence_of(
        &[("0_0.raw", "transient", "tran")],
        vec![analysis("tran", &[0], 0, 0, 0)],
        Vec::new(),
    );
    let errors = format!("{TRAN_ABORTED}{UNFINISHED_EXIT}");
    let (found, session) = ran(
        "record-last",
        &request,
        &[("0_0.raw", transient("Transient Analysis", 538))],
        &errors,
        1,
    );
    found.unwrap();
    let plot = stored(&session.join("0_0.arrow"));
    assert_eq!(plot.failed(), Some(MARK_ABORTED));
    assert_eq!(plot.points(), 538);
    // SAFETY: as above.
    assert!(unsafe { waveforms_read::Waveforms::open(&session.join("0_0.arrow")) }.is_err());
    let result = session_of(&files_in(&session, &[]));
    assert_eq!(result.failed.len(), 1);
    let failed = &result.failed[0];
    assert_eq!(failed.plots, ["0_0.arrow"]);
    assert_eq!(failed.fate.as_known(), Some(Fate::ABORTED));
    assert_eq!(failed.words, TRAN_WORDS);
    assert_eq!(failed.log, tail(&errors));
    // Of the same, ngspice's other exits fail it: 0, which it gives of an
    // analysis that completed, 1 without its words, 2, and a signal's.
    for (label, errors, status) in [
        ("record-last-0", errors.clone(), 0),
        ("record-last-no-words", TRAN_ABORTED.to_string(), 1),
        ("record-last-2", errors.clone(), 2),
        ("record-last-signal", errors.clone(), 137),
    ] {
        let (found, session) = ran(
            label,
            &request,
            &[("0_0.raw", transient("Transient Analysis", 538))],
            &errors,
            status,
        );
        assert!(
            matches!(&found, Err(Error::Failed(why)) if why.starts_with("ngspice failed:\n")),
            "{label}: {found:?}"
        );
        assert_eq!(listed(&session), Vec::<String>::new(), "{label}");
    }
    // A completed analysis that ngspice exits 1 after fails as ever.
    let completed = "ledare-status: tran started\nledare-status: tran completed\n\
                     ledare-status: write ./0_0.raw\nledare-status: end\n";
    let (found, _) = ran(
        "record-completed-1",
        &request,
        &[("0_0.raw", transient("Transient Analysis", 3))],
        &format!("{completed}{UNFINISHED_EXIT}"),
        1,
    );
    assert!(matches!(found, Err(Error::Failed(why)) if why.starts_with("ngspice failed:\n")));
}

#[test]
fn an_abort_that_writes_no_plot_or_another_kinds_gives_its_table_of_no_rows() {
    // An operating point that isn't found, whose write found nothing to
    // write; then, in the same reading, a noise analysis whose operating
    // point isn't found either, whose writes each wrote the constants'
    // plot; then an AC analysis that completes after them. ngspice exits 0,
    // by the last analysis's status.
    let request = sequence_of(
        &[
            ("0_0.raw", "operating point", "op"),
            ("0_1.raw", "noise spectral density curves", "noise"),
            ("0_1_noise.raw", "integrated noise", "noise_totals"),
            ("0_2.raw", "ac analysis", "ac"),
            ("0_op.raw", "operating point", "capture"),
        ],
        vec![
            analysis("op", &[0], 0, 0, 0),
            analysis("noise", &[1, 2], 0, 0, 0),
            analysis("ac", &[3], 0, 0, 0),
        ],
        vec![capture(4, 0, 0, 0, 3)],
    );
    let noise = NOISE_ABORTED.replace("0_0", "0_1");
    let errors = format!(
        "{OP_ABORTED}{noise}ledare-status: ac started\nledare-status: ac completed\n\
         ledare-status: write ./0_2.raw\nledare-status: end\nledare-status: write ./0_op.raw\n"
    );
    let mut ac = b"Title: * a bench\nPlotname: AC Analysis\nFlags: complex\nNo. Variables: 2\n\
        No. Points: 2\nVariables:\n\t0\tfrequency\tfrequency\n\t1\tv(out)\tvoltage\nBinary:\n"
        .to_vec();
    for value in 0..8 {
        ac.extend_from_slice(&f64::from(value).to_le_bytes());
    }
    let (found, session) = ran(
        "record-unwritten",
        &request,
        &[
            ("0_1.raw", constants()),
            ("0_1_noise.raw", constants()),
            ("0_2.raw", ac),
            ("0_op.raw", plot_of("Operating Point", 0.25)),
        ],
        &errors,
        0,
    );
    found.unwrap();
    // Each plot that counts as not written: its table, its sweep first, of
    // no rows, marked, the noise analysis's as having followed the abort in
    // its reading.
    for (file, role, vectors, mark) in [
        ("0_0.arrow", "op", vec!["v(out)"], MARK_ABORTED),
        (
            "0_1.arrow",
            "noise",
            vec!["frequency", "v(out)"],
            FAILED_AFTER,
        ),
        (
            "0_1_noise.arrow",
            "noise_totals",
            vec!["v(out)"],
            FAILED_AFTER,
        ),
    ] {
        let plot = stored(&session.join(file));
        assert_eq!(plot.plot(), role, "{file}");
        assert_eq!(plot.points(), 0, "{file}");
        assert_eq!(plot.failed(), Some(mark), "{file}");
        let names: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, vectors, "{file}");
    }
    // The AC analysis and the capture, which followed the aborts, as
    // ngspice wrote them, marked.
    let ac = stored(&session.join("0_2.arrow"));
    assert_eq!((ac.points(), ac.complex()), (2, true));
    assert_eq!(ac.failed(), Some(FAILED_AFTER));
    assert_eq!(
        stored(&session.join("0_op.arrow")).failed(),
        Some(FAILED_AFTER)
    );
    let result = session_of(&files_in(&session, &[]));
    let fates: Vec<(Vec<String>, Option<Fate>)> = result
        .failed
        .iter()
        .map(|failed| (failed.plots.clone(), failed.fate.as_known()))
        .collect();
    assert_eq!(
        fates,
        vec![
            (vec!["0_0.arrow".to_string()], Some(Fate::ABORTED)),
            (
                vec!["0_1.arrow".to_string(), "0_1_noise.arrow".to_string()],
                Some(Fate::AFTER)
            ),
            (vec!["0_2.arrow".to_string()], Some(Fate::AFTER)),
            (vec!["0_op.arrow".to_string()], Some(Fate::AFTER)),
        ]
    );
    assert!(result.failed.iter().all(|failed| failed.words == OP_WORDS));
}

#[test]
fn a_write_that_fails_within_an_abort_or_an_error_just_outside_it_fails_the_session() {
    let request = sequence_of(
        &[
            ("0_0.raw", "operating point", "op"),
            ("0_op.raw", "operating point", "capture"),
        ],
        vec![analysis("op", &[0], 0, 0, 0)],
        vec![capture(1, 0, 0, 0, 1)],
    );
    let exit = UNFINISHED_EXIT;
    // The write opened no file, and said nothing of having nothing to write,
    // as where it couldn't open its file: missing.
    let failing = OP_ABORTED.replace("Error during 'write': no writable vector found.\n", "");
    let (found, session) = ran(
        "record-write-fails",
        &request,
        &[("0_op.raw", plot_of("Operating Point", 0.25))],
        &format!("{failing}ledare-status: write ./0_op.raw\n{exit}"),
        1,
    );
    assert!(
        matches!(&found, Err(Error::Failed(why)) if why.starts_with("missing 0_0.raw:\n")),
        "{found:?}"
    );
    assert_eq!(listed(&session), Vec::<String>::new());
    // A plot that ngspice stated that it wrote and that is cut short fails
    // whatever its header names.
    let mut cut = transient("Transient Analysis", 3);
    cut.truncate(cut.len() - 3);
    let tran = sequence_of(
        &[("0_0.raw", "transient", "tran")],
        vec![analysis("tran", &[0], 0, 0, 0)],
        Vec::new(),
    );
    let (found, _) = ran(
        "record-cut",
        &tran,
        &[("0_0.raw", cut)],
        &format!("{TRAN_ABORTED}{exit}"),
        1,
    );
    assert!(
        matches!(
            &found,
            Err(Error::Failed(why))
                if why.starts_with("0_0.raw: raw plot has an invalid binary payload length\n")
        ),
        "{found:?}"
    );
    // A plot of the analysis's kind with vectors other than its table's.
    let (found, _) = ran(
        "record-other-vectors",
        &tran,
        &[(
            "0_0.raw",
            transient("Transient Analysis", 2).replace_bytes("v(out)", "v(oth)"),
        )],
        &format!("{TRAN_ABORTED}{exit}"),
        1,
    );
    assert!(
        matches!(&found, Err(Error::Failed(why)) if why.contains("is not in the request's table")),
        "{found:?}"
    );
    // The capture's error, just after the end of the abort's output
    // commands, is no abort's.
    let (found, _) = ran(
        "record-capture-error",
        &request,
        &[("0_op.raw", plot_of("Operating Point", 0.25))],
        &format!(
            "{OP_ABORTED}error: circuit reload failed.\nledare-status: write ./0_op.raw\n{exit}"
        ),
        1,
    );
    assert!(
        matches!(
            &found,
            Err(Error::Failed(why))
                if why.starts_with("ngspice reported an error: error: circuit reload failed.\n")
        ),
        "{found:?}"
    );
    // An error within a completed analysis's output commands is no abort's
    // either.
    let completed = "ledare-status: op started\nledare-status: op completed\n\
                     Error: no such vector v(x)\nledare-status: write ./0_0.raw\n\
                     ledare-status: end\nledare-status: write ./0_op.raw\n";
    let (found, _) = ran(
        "record-completed-error",
        &request,
        &[
            ("0_0.raw", plot_of("Operating Point", 0.5)),
            ("0_op.raw", plot_of("Operating Point", 0.25)),
        ],
        completed,
        0,
    );
    assert!(
        matches!(
            &found,
            Err(Error::Failed(why)) if why.starts_with("ngspice reported an error: Error: no such vector")
        ),
        "{found:?}"
    );
}

#[test]
fn an_abort_of_a_devices_or_a_requests_error_fails_the_session_in_ngspices_words() {
    // ngspice aborts the operating point and exits 1, after its words of a
    // batch that ran nothing, as of an abort that it records; the session
    // fails, ngspice's own line first, and publishes nothing.
    let request = sequence_of(
        &[
            ("0_0.raw", "operating point", "op"),
            ("0_op.raw", "operating point", "capture"),
        ],
        vec![analysis("op", &[0], 0, 0, 0)],
        vec![capture(1, 0, 0, 0, 1)],
    );
    for (label, aborted, first) in [
        (
            "record-badparm",
            BADPARM_ABORTED,
            "Fatal error: BSIM4v5: mosfet nm, model m1: Effective channel length <= 0\n",
        ),
        (
            "record-notfound",
            NOTFOUND_ABORTED,
            "Error: no data saved for D.C. Operating point analysis; analysis not run\n",
        ),
    ] {
        let (found, session) = ran(
            label,
            &request,
            &[
                ("0_0.raw", constants()),
                ("0_op.raw", plot_of("Operating Point", 0.25)),
            ],
            &format!("{aborted}ledare-status: write ./0_op.raw\n{UNFINISHED_EXIT}"),
            1,
        );
        assert!(
            matches!(&found, Err(Error::Failed(why)) if why.starts_with(first)),
            "{label}: {found:?}"
        );
        assert_eq!(listed(&session), Vec::<String>::new(), "{label}");
    }
    // An error within a recordable abort's output commands but its words
    // of a write that found nothing to write is no abort's.
    let written = OP_ABORTED.replace(
        "Error during 'write': no writable vector found.\n",
        "Error during 'write': no writable vector found.\nError: no such vector v(x)\n",
    );
    let (found, _) = ran(
        "record-output-error",
        &request,
        &[("0_op.raw", plot_of("Operating Point", 0.25))],
        &format!("{written}ledare-status: write ./0_op.raw\n{UNFINISHED_EXIT}"),
        1,
    );
    assert!(
        matches!(
            &found,
            Err(Error::Failed(why))
                if why.starts_with("ngspice reported an error: Error: no such vector v(x)\n")
        ),
        "{found:?}"
    );
}

#[test]
fn a_transient_stored_from_later_that_aborts_before_it_holds_no_rows() {
    // ngspice stored no point of it, and its write found nothing to write.
    let request = sequence_of(
        &[("0_0.raw", "transient", "tran")],
        vec![analysis("tran", &[0], 0, 0, 0)],
        Vec::new(),
    );
    let errors = TRAN_ABORTED.replace(
        "ledare-status: write ./0_0.raw\n",
        "Warning from checkvalid: vector a is not available or has zero length.\n\
         Error during 'write': no writable vector found.\n",
    );
    let (found, session) = ran(
        "record-stored-later",
        &request,
        &[],
        &format!("{errors}{UNFINISHED_EXIT}"),
        1,
    );
    found.unwrap();
    let plot = stored(&session.join("0_0.arrow"));
    assert_eq!(plot.points(), 0);
    assert_eq!(plot.failed(), Some(MARK_ABORTED));
    let names: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["time", "v(out)"]);
    // Or, written plainly, its plot of no points.
    let (found, session) = ran(
        "record-stored-later-plain",
        &request,
        &[("0_0.raw", transient("Transient Analysis", 0))],
        &format!("{TRAN_ABORTED}{UNFINISHED_EXIT}"),
        1,
    );
    found.unwrap();
    assert_eq!(stored(&session.join("0_0.arrow")).points(), 0);
}

/// Replaces bytes of a raw plot.
trait ReplaceBytes {
    fn replace_bytes(self, from: &str, to: &str) -> Vec<u8>;
}

impl ReplaceBytes for Vec<u8> {
    fn replace_bytes(self, from: &str, to: &str) -> Vec<u8> {
        let at = self
            .windows(from.len())
            .position(|window| window == from.as_bytes())
            .unwrap();
        let mut found = self[..at].to_vec();
        found.extend_from_slice(to.as_bytes());
        found.extend_from_slice(&self[at + from.len()..]);
        found
    }
}

#[test]
fn a_sequence_that_isnt_one_is_refused_before_ngspice_runs() {
    let outputs = [
        ("0_0.raw", "operating point", "op"),
        ("0_op.raw", "operating point", "capture"),
    ];
    for (analyses, captures, why) in [
        (
            vec![analysis("tf", &[0], 0, 0, 0)],
            vec![capture(1, 0, 0, 0, 1)],
            "the request's analysis 0 is of the command \"tf\", which runs no analysis of a deck's",
        ),
        (
            vec![analysis("op", &[], 0, 0, 0)],
            vec![capture(1, 0, 0, 0, 1)],
            "the request's analysis 0 has no plot",
        ),
        (
            vec![analysis("op", &[2], 0, 0, 0)],
            vec![capture(1, 0, 0, 0, 1)],
            "the request's analysis 0 names its output 2, which isn't a plot of the request's",
        ),
        (
            vec![analysis("op", &[0], 0, 0, 0)],
            vec![capture(1, 0, 0, 0, 2)],
            "the request's capture 0 follows 2 of its analyses, out of its place",
        ),
        (
            vec![analysis("op", &[0], 0, 0, 0)],
            Vec::new(),
            "0_op.raw is the plot of 0 of the request's analyses and captures, where each plot is \
             one's",
        ),
        (
            vec![analysis("op", &[0, 1], 0, 0, 0)],
            vec![capture(1, 0, 0, 0, 1)],
            "0_op.raw is the plot of 2 of the request's analyses and captures, where each plot is \
             one's",
        ),
    ] {
        let request = sequence_of(&outputs, analyses, captures);
        assert_eq!(refused(&request), Some(why.to_string()), "{why}");
    }
}
