# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap between two rails, each row beside its own taps, that would move
the rows past the placement's reach, 2^53 nm: refused at `place_rows`,
where the rows' coordinates would pass 64 bits in a later sum."""

def layout():
    upper = rail("upper", net("vdd"))
    lower = rail("lower", net("vss"))
    place_rows(
        [
            rail("top", net("vdd")),
            row("loads", "M3 M4", sd = "down"),
            upper,
            lower,
            row("pair", "M1 M2", sd = "up"),
            row("tail", "M0", sd = "up"),
            rail("ground", net("vss")),
        ],
        gaps = [least_gap(upper, lower, 4611686018427387904)],
    )
