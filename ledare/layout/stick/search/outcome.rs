// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the search reads of a draw report's outcome: a draw's area counts
//! only where every stage that it drew passed, as a report keeps the cell's
//! geometry where `finish` or a check after it failed; and the outcome in a
//! few words.

use crate::report::limit_met::Limit;
use crate::report::{DrawReport, FailureKind, Stage};

/// The cell's area in nm², of a draw whose every stage passed; `None` of
/// one that failed, whatever cell its report keeps.
pub fn passed_area(report: &DrawReport) -> Option<i64> {
    if !report.outcome.as_option().is_some_and(|o| o.passed) {
        return None;
    }
    report
        .cell
        .as_option()
        .filter(|cell| cell.area > 0)
        .map(|cell| cell.area)
}

/// [`passed_area`] in µm².
pub fn area(report: &DrawReport) -> Option<f64> {
    passed_area(report).map(|area| area as f64 / 1e6)
}

/// The lowering's CPU time, in seconds, where the draw reached it:
/// informational, as no decision reads it.
pub fn lowering_cpu(report: &DrawReport) -> f64 {
    report.work.as_option().map_or(0.0, |work| {
        work.cpu
            .iter()
            .find(|t| t.stage.as_known() == Some(Stage::LOWERING))
            .map_or(0.0, |t| t.seconds)
    })
}

/// The limit that a lowering met, at its value, as the lowering's record
/// of it gives them (`Outcome.limit_met`), `work=10`, `conflicts=100000` or
/// `budget=110`, with the pass and the solve that met it; or, of a report
/// without the record, by its kind at the limits that it solved at
/// (`DrawReport.limits`); or the drawing's deadline, the tool's, which no
/// limit of the lowering's raises. `None` of another failure.
pub fn limit_met(report: &DrawReport) -> Option<String> {
    let outcome = report.outcome.as_option()?;
    if outcome.stage.as_known() != Some(Stage::LOWERING) {
        return None;
    }
    let kind = outcome.kind.as_known()?;
    if kind == FailureKind::DEADLINE {
        return Some("the drawing's deadline".to_string());
    }
    if let Some(met) = outcome.limit_met.as_option()
        && let Some(limit) = &met.limit
    {
        let at = match limit {
            Limit::Work(v) => format!("work={v}"),
            Limit::Conflicts(c) => format!("conflicts={c}"),
            Limit::Budget(v) => format!("budget={v}"),
        };
        let whose = match (met.lowering_pass.as_str(), met.what.as_str()) {
            ("", _) => return Some(at),
            (pass, "") => format!("the `{pass}` pass's metric"),
            (pass, what) => format!("the `{pass}` pass's solve of {what}"),
        };
        return Some(format!("{at} ({whose})"));
    }
    let limits = report.limits.as_option();
    Some(match kind {
        FailureKind::WORK_LIMIT => limits.map_or("work".into(), |l| format!("work={}", l.work)),
        FailureKind::CONFLICT_LIMIT => {
            limits.map_or("conflicts".into(), |l| format!("conflicts={}", l.conflicts))
        }
        FailureKind::OUT_OF_BUDGET => {
            limits.map_or("budget".into(), |l| format!("budget={}", l.budget))
        }
        _ => return None,
    })
}

/// What a report says in a few words: its area and size where it passed,
/// else the stage that failed and the failure's kind. A lowering that met
/// a limit names it, at its value ([`limit_met`]): a freed one "needs
/// raised limits" where it ran at the build's, and needs more than
/// `--limits` where `raised`, as the search gave it those; a strict one,
/// always at the build's, fails there.
pub fn said(report: &DrawReport, raised: bool) -> String {
    if let Some(area) = area(report) {
        let cell = report.cell.as_option();
        return format!(
            "{area:.1} µm² ({:.3} × {:.3} µm)",
            cell.map_or(0, |c| c.width) as f64 / 1e3,
            cell.map_or(0, |c| c.height) as f64 / 1e3
        );
    }
    let Some(outcome) = report.outcome.as_option() else {
        return "no outcome".to_string();
    };
    let kind = outcome.kind.as_known();
    if let Some(met) = limit_met(report) {
        let deadline = kind == Some(FailureKind::DEADLINE);
        return match (report.freed.as_option().is_some(), raised) {
            _ if deadline => format!("lowering stopped at {met}"),
            (true, false) => format!("needs raised limits at {met}"),
            (true, true) => format!("needs limits beyond `--limits` at {met}"),
            (false, _) => format!("lowering fails at {met}"),
        };
    }
    match (outcome.stage.as_known(), kind) {
        (Some(Stage::LOWERING), Some(kind)) => format!("lowering fails ({kind:?})"),
        (Some(stage), _) => format!("{stage:?} fails"),
        (None, _) => "fails".to_string(),
    }
}
