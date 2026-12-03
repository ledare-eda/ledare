// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The goldens of the network's golden cells (network_golden_cells.rs),
//! as record_network_goldens.rs recorded them: a cell's networks'
//! description's SHA-256, or the words of what their build raised.

pub const GOLDENS: &[(&str, &str)] = &[
    (
        "straps",
        "81ae0c1d5bdb92494fac2bd6dac058da436b653f15ca24c11f24be377343491b",
    ),
    (
        "contacts",
        "6fbbef1975431123e33925d00ecd46c1246e427ece346254f550323cfa222793",
    ),
    (
        "plates",
        "55b54a8bfb2dbdd84e2d5411709db344331c69e4f421f8c91078b0ab5fbdb015",
    ),
    (
        "plates, a nanometre off",
        "e816fb478f4dcd8c0eac1a348d79de0d786bfc17a2d3721003c097456c609899",
    ),
    (
        "poly",
        "6830100c62272d7612a4433db771fa06bb66afbda08e4b9794d934ebed87fcbf",
    ),
    (
        "pin end",
        "eb7a1143452b202a755f0683e696b95420e93670d404d23818f278154cca8da6",
    ),
    (
        "corner",
        "206603e11af1e25ba2ba5a4f9af399e059c37b23e057e386f21503223399ea0c",
    ),
    (
        "corner, rising",
        "bc77774571c28540ff645b71babbd94bbe31de343a7a50dfa65ec4c57381dc58",
    ),
];
