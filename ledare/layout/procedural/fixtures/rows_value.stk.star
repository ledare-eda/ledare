# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The placed rows' pins, which `fail` shows: a rail's, and the names of
the tail's."""

def layout():
    rows = place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    ground = rows.contacts["ground.rail"]
    fail("\n".join([
        "%d pins" % len(rows.contacts),
        "%s of %s on %s: %d %d %d %d, centre %d %d" % (
            ground.name,
            ground.net.name,
            ground.layer,
            ground.rect.x0,
            ground.rect.y0,
            ground.rect.x1,
            ground.rect.y1,
            ground.rect.cx,
            ground.rect.cy,
        ),
        " ".join(sorted([name for name in rows.contacts if name.startswith("tail.")])),
    ]))
