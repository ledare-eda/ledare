// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Dumps the reported `Choices` of the lowerings that the `StatedBackTest`
//! cases state back, the five Stick baselines', routing/lowering's
//! requests_test.py's seven (`rows_cases::stated`) and its sides_test.py's
//! two (`lowering_cases::sides`), as a binary
//! `ledare.routing.PinsCases` message (read by `:update_pins_cases` to
//! regenerate `ledare/layout/routing/testdata/pins_cases.txtpb` end to end).

use std::io::Write;

use buffa::{Message, MessageField};
use pins_cases_rust_proto::ledare::routing::{PinsCase, PinsCases};

fn main() {
    let cases = stick_cases::stick_requests::stated_back_baseline_choices()
        .into_iter()
        .chain(rows_cases::stated::baseline_choices())
        .chain(lowering_cases::sides::baseline_choices())
        .map(|(name, why, choices)| PinsCase {
            name: name.to_string(),
            why: why.to_string(),
            choices: MessageField::some(choices),
            ..Default::default()
        })
        .collect();
    let payload = PinsCases {
        cases,
        ..Default::default()
    };
    let bytes = payload.encode_to_vec();
    let mut out = std::io::stdout().lock();
    out.write_all(&bytes).expect("write PinsCases");
}
