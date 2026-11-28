//! The parity gate of E3's lowering cases from `lowered_test.py` built in Rust
//! (`expansion_cases::e3_cases` for the 36 drawer-captured cases and
//! `expansion_cases::e3_direct_room_cases` for the 1 direct `NeededRoom` case),
//! held byte for byte to the base Python recording
//! (`//framework_tests:lowering_requests_record`) with drawer-captured requests
//! and direct room queries counted and reported separately.

use std::process::ExitCode;

fn main() -> ExitCode {
    let drawer = expansion_cases::e3_cases();
    let drawer_reqs: usize = drawer.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== drawer-captured cases: {} cases, {drawer_reqs} requests ===",
        drawer.len()
    );
    let drawer_rc = lowering_cases::gate::run("expansion_e3_parity", &drawer);

    let direct = expansion_cases::e3_direct_room_cases();
    let direct_reqs: usize = direct.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== direct NeededRoom queries (test-built, not drawer-captured): {} cases, \
         {direct_reqs} requests ===",
        direct.len()
    );
    let direct_rc = lowering_cases::gate::run("expansion_e3_parity (direct)", &direct);

    if drawer_rc == ExitCode::SUCCESS && direct_rc == ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
