// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The goldens of the network's golden cells (network_golden_cells.rs),
//! as record_network_goldens.rs recorded them: a cell's networks'
//! description's SHA-256, or the words of what their build raised.

pub const GOLDENS: &[(&str, &str)] = &[
    (
        "straps",
        "a798b908a299628e2eac854fad35bccd722da8ec385bd92cd9d84fb330203c5b",
    ),
    (
        "contacts",
        "059fb4cf8fbb322f5447c594e302b94230a8e2c6e0db554b4de2d5bbe3c37697",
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
        "ad72096c88e0119a66bc8299166b0164a7ff070d95029219bb15460e3c7f2902",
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
