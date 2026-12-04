// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The goldens of the network's golden cells (network_golden_cells.rs),
//! as record_network_goldens.rs recorded them: a cell's networks'
//! description's SHA-256, or the words of what their build raised.

pub const GOLDENS: &[(&str, &str)] = &[
    (
        "straps",
        "4b4f24caa0bdd9bfeeac33232904d0b17c013cb1960857f386d726332e6c328b",
    ),
    (
        "contacts",
        "168cb02bf0421de4a55bae048cd23955058ba8aa99b9ceb7894c3081e644a3b2",
    ),
    (
        "plates",
        "e52d0161c345c4b89728554a3ea1fd616cc565b3ccc3b15a8324fc4d6de0d908",
    ),
    (
        "plates, a nanometre off",
        "a58167558f6e3d9e555761933be3d8d310057b46b8ef9c5b904c060a7d8ce3db",
    ),
    (
        "poly",
        "a40ac552045105064e94305b269f729ad57bbee090bf87c597af07c89cf166fd",
    ),
    (
        "pin end",
        "a6f885131d76d7bd53cc56cf268b90166f167ba057f3cf1f79bd3aa2c5713395",
    ),
    (
        "corner",
        "7f24bdfb3133c1c04a994806bc57d6131ee0fa18f338a1e84c623e9f25fe3f20",
    ),
    (
        "corner, rising",
        "bc61c3f30ecf53a031eda0eb95d09004313236ff5a1e63691b453943dfc7f697",
    ),
];
