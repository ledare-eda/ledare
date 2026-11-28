//! Dumps the five `StatedBackTest` baseline lowerings' reported `Choices` as a
//! binary `ledare.routing.PinsCases` message (read by `:update_pins_cases` to
//! regenerate `ledare/layout/routing/testdata/pins_cases.txtpb` end to end).

use std::io::Write;

use buffa::{Message, MessageField};
use pins_cases_rust_proto::ledare::routing::{PinsCase, PinsCases};

fn main() {
    let cases = stick_cases::stick_requests::stated_back_baseline_choices()
        .into_iter()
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
