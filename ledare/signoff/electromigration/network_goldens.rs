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
        "c63620b348b15dac190d1325a2c309a929f16ffd3998b0c0cbd3ff2becf6a104",
    ),
    (
        "corner, rising",
        "d31e2ce3f2b7786a952d38bec1809dc8f4ad18cccf0bbc5104460f78e677a6d5",
    ),
];
