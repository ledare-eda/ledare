# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Fresh geometry panels in rc_reduction.md, including the refused inputs."""

visibility(["//scratch/..."])

# Each pair of count and finger width defines a whole device. All lengths
# in the two tables are in nm. Keep row indices stable for the research log.
def _device(count, width):
    return {"fingers": count, "w": {"nm": count * width}}

def _switch(count, width, length, wire, rail):
    return {
        "header": dict(_device(count, width), l = {"nm": length}),
        "rail_width": {"nm": rail},
        "wire_width": {"nm": wire},
    }

def _bridge(p, pw, n, nw, wire, rail, lx):
    return {
        "high_side": _device(p, pw),
        "low_side": _device(n, nw),
        "lx_width": {"nm": lx},
        "rail_width": {"nm": rail},
        "wire_width": {"nm": wire},
    }

# Switch fingers, finger width, channel length, wire and rail widths.
SWITCHES = {
    "gf180mcuD": [
        _switch(24, 5500, 320, 750, 2500),
        _switch(34, 4750, 280, 2250, 1100),
        _switch(42, 4300, 300, 1900, 1700),
        _switch(44, 5650, 330, 2100, 1400),
        _switch(46, 3850, 400, 1300, 2250),
        _switch(48, 5700, 320, 1800, 1550),
        _switch(52, 4500, 280, 2000, 1100),
        _switch(54, 5950, 360, 950, 2100),
        _switch(58, 4350, 320, 2400, 2200),
        _switch(64, 3550, 280, 1800, 1250),
        _switch(68, 6350, 400, 1200, 1800),
        _switch(78, 4200, 350, 2400, 1400),
    ],
    "sky130A": [
        _switch(16, 5750, 180, 750, 2000),
        _switch(26, 4650, 250, 1950, 900),
        _switch(64, 3600, 240, 1750, 1500),
        _switch(80, 5850, 200, 1250, 2200),
        _switch(92, 4750, 180, 2300, 1600),
        _switch(98, 5500, 250, 1750, 1900),
        _switch(104, 4800, 250, 2200, 1400),
        _switch(108, 3500, 180, 1550, 2200),
        _switch(114, 5850, 200, 2400, 1800),
        _switch(122, 3900, 220, 1750, 1350),
        _switch(126, 6250, 300, 2200, 2100),
        _switch(140, 4350, 180, 1750, 1700),
    ],
}

# High-side fingers and width, low-side fingers and width, then three
# routing widths (wire, rail and switch node).
BRIDGES = {
    "gf180mcuD": [
        _bridge(100, 4800, 64, 4400, 2500, 2150, 8000),
        _bridge(118, 5000, 68, 4700, 3150, 2200, 7850),
        _bridge(134, 5300, 72, 4450, 2550, 3000, 8900),
        _bridge(144, 4900, 80, 4800, 3000, 3250, 10000),
        _bridge(150, 5200, 66, 5350, 3500, 2750, 8000),
        _bridge(160, 4650, 64, 4650, 3300, 2000, 8400),
        _bridge(166, 4700, 68, 4550, 2550, 3150, 7600),
        _bridge(170, 4600, 78, 4500, 3100, 3800, 10100),
        _bridge(180, 4200, 84, 3850, 2500, 3100, 8250),
        _bridge(186, 5150, 72, 4900, 2600, 2800, 8050),
        _bridge(198, 4450, 76, 4050, 2950, 3450, 9250),
        _bridge(210, 4800, 88, 4800, 3750, 2850, 9900),
    ],
    "sky130A": [
        _bridge(380, 4850, 78, 4500, 1100, 1200, 1150),
        _bridge(404, 4700, 88, 4100, 1500, 1250, 1500),
        _bridge(420, 4900, 90, 4400, 1350, 1700, 1250),
        _bridge(446, 4500, 84, 4500, 1200, 1350, 1400),
        _bridge(464, 5000, 102, 4100, 1100, 1800, 1450),
        _bridge(480, 4550, 94, 4350, 1300, 1300, 1550),
        _bridge(494, 4750, 100, 3900, 1050, 1050, 1050),
        _bridge(500, 4600, 104, 3800, 1000, 1170, 1150),
        _bridge(512, 4400, 108, 3900, 1180, 1000, 1140),
        _bridge(524, 4300, 94, 4150, 1400, 1300, 1550),
        _bridge(540, 4050, 100, 3900, 1110, 1720, 1350),
        _bridge(580, 4000, 114, 3350, 1720, 2150, 1750),
    ],
}
