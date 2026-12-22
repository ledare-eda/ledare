// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words with which the cell records an end pad's outcome.

use super::*;

#[test]
fn wire_end_pad_status_maps_every_pass_outcome() {
    let cases = [
        (true, "", "", "", EndPadStatus::END_PAD_DRAWN, ""),
        (
            true,
            "ignored when drawn",
            "ignored",
            "ignored",
            EndPadStatus::END_PAD_DRAWN,
            "",
        ),
        (
            false,
            relaxed_fill::COVERED,
            "",
            "",
            EndPadStatus::END_PAD_ALREADY_COVERED,
            "",
        ),
        (
            false,
            STATED_PADS,
            "tight pitch",
            "",
            EndPadStatus::END_PAD_STATED_NO_END_PADS,
            "tight pitch",
        ),
        (
            false,
            STATED_PADS,
            "",
            "",
            EndPadStatus::END_PAD_STATED_NO_END_PADS,
            "",
        ),
        (
            false,
            relaxed_pads::STATED_FILL,
            "",
            "notch stays",
            EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL,
            "notch stays",
        ),
        (
            false,
            relaxed_pads::STATED_FILL,
            "",
            "",
            EndPadStatus::END_PAD_BLOCKED,
            relaxed_pads::PARTNER_FILL_STATED,
        ),
        (
            false,
            "metal or cut spacing, or abutment",
            "",
            "",
            EndPadStatus::END_PAD_BLOCKED,
            "metal or cut spacing, or abutment",
        ),
        (
            false,
            "",
            "",
            "",
            EndPadStatus::END_PAD_STATUS_UNSPECIFIED,
            "",
        ),
    ];
    for (drawn, pass_why, pad_why, fill_why, want_status, want_why) in cases {
        let got = wire_end_pad_status(
            drawn,
            pass_why,
            || pad_why.to_string(),
            || fill_why.to_string(),
        );
        assert_eq!(
            got,
            (want_status, want_why.to_string()),
            "drawn={drawn} pass_why={pass_why:?} pad_why={pad_why:?} fill_why={fill_why:?}"
        );
    }
}
