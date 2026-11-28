//! The parity gate of E4's 34 lowering cases from `lowered_test.py` built in
//! Rust (`expansion_cases::e4_cases`), held byte for byte to the base Python
//! recording (`//framework_tests:lowering_requests_record`).
//!
//! For `test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point`,
//! Python's `assertRaises(ConstraintError)` inspected `.conflict` without
//! formatting `str(err)`, leaving `ConstraintError`'s lazy room thunk
//! unevaluated unless `str(err)` is forced at base when recording the baseline;
//! with `str(raised.exception)` forced at base, all 8 requests (6 `First` + 2
//! `Room`) are captured and compared byte-for-byte here alongside the other 33
//! cases (84 requests total).

use std::process::ExitCode;

fn main() -> ExitCode {
    let cases = expansion_cases::e4_cases();
    let reqs: usize = cases.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== drawer-captured cases: {} cases, {reqs} requests ===",
        cases.len()
    );
    lowering_cases::gate::run("expansion_e4_parity", &cases)
}
