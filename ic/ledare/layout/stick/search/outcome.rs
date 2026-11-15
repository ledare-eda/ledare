//! What the search reads of a draw report's outcome: a draw's area counts
//! only where every stage that it drew passed, as a report keeps the cell's
//! geometry where `finish` or a check after it failed; and the outcome in a
//! few words.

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

/// What a report says in a few words: its area and size where it passed,
/// else the stage that failed and the failure's kind; a freed lowering
/// that met a limit "needs raised limits", which the lowering's limits as a
/// parameter will allow.
pub fn said(report: &DrawReport) -> String {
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
    let limit = matches!(
        kind,
        Some(FailureKind::WORK_LIMIT | FailureKind::OUT_OF_BUDGET | FailureKind::DEADLINE)
    );
    if limit && report.freed.as_option().is_some() {
        return match kind {
            Some(kind) => format!("needs raised limits ({kind:?})"),
            None => "needs raised limits".to_string(),
        };
    }
    match (outcome.stage.as_known(), kind) {
        (Some(Stage::LOWERING), Some(kind)) => format!("lowering fails ({kind:?})"),
        (Some(stage), _) => format!("{stage:?} fails"),
        (None, _) => "fails".to_string(),
    }
}
