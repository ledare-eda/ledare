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
        "3e9b796c2f58c709eab587d875fb32edb5286212593f6036d89cc7c1189d7469",
    ),
    (
        "plates, a nanometre off",
        "fd7f8b13f8a5af193c51c0075d3657a3e722fe77828163c7c178889b4668a4c1",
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
