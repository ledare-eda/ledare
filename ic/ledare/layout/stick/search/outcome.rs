//! What the search reads of a draw report's outcome: a draw's area counts
//! only where every stage that it drew passed, as a report keeps the cell's
//! geometry where `finish` or a check after it failed; and the outcome in a
//! few words.

use crate::report::{DrawReport, FailureKind, Stage};

/// The cell's area in µm², of a draw whose every stage passed; `None` of
/// one that failed, whatever cell its report keeps.
pub fn area(report: &DrawReport) -> Option<f64> {
    if !report.outcome.as_option().is_some_and(|o| o.passed) {
        return None;
    }
    report
        .cell
        .as_option()
        .filter(|cell| cell.area > 0)
        .map(|cell| cell.area as f64 / 1e6)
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
