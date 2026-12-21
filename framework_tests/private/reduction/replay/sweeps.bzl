# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parameter overrides and test selections in the structural sweep."""

visibility(["//scratch/..."])

_AC = ["frequency_response", "operating_point", "offset"]

def _case(block, tests, **parameters):
    return dict(
        block = "//blocks/" + block,
        parameters = parameters,
        tests = ["test_" + t for t in tests],
    )

def _nm(n):
    return {"nm": n}

def _fingers(n, width = None):
    dev = {"fingers": n}
    if width:
        dev["w"] = _nm(n * width)
    return dev

def _amplifier(block, i, cc, rz, drivers):
    rate = [80, 90, 110, 120][i]
    patch = dict(
        cc_width = _nm(cc * rate // 100),
        rz_length = _nm(rz * (200 - rate) // 100),
    )
    if i >= 2:
        patch["driver"] = _fingers(drivers[i - 2])
    return _case(block, _AC + (["slewing"] if i in (0, 3) else []), **patch)

def _bridge(i, gf):
    if gf:
        widths = [(1500, 1500, 3000), (3000, 2000, 6000), (4000, 3000, 10000), (5000, 3500, 12000)]
        counts = [(150, 80), (200, 64)]
    else:
        widths = [(1000, 1000, 1000), (1750, 1750, 2000), (2000, 2000, 2500), (2250, 2250, 3000)]
        counts = [(500, 80), (440, 125)]
    wire, rail, lx = widths[i]
    patch = dict(wire_width = _nm(wire), rail_width = _nm(rail), lx_width = _nm(lx))
    if i >= 2:
        high, low = counts[i - 2]
        patch.update(high_side = _fingers(high), low_side = _fingers(low))
    return _case("buck_stage", ["high_side_drop", "low_side_drop", "switching"], **patch)

def structural_cases(pdk, i):
    """Return sizing_test arguments by family, including rejected layouts.

    Args:
      pdk: Process for this set of cases.
      i: Zero-based position in the four-candidate sweep.

    Returns:
      A dictionary keyed by family, each entry giving the block, tests
      and parameter overrides for one sizing comparison.
    """
    if pdk not in ("gf180mcuD", "sky130A") or i not in range(4):
        fail("Unknown process or sweep index")
    gf = pdk == "gf180mcuD"
    width = _nm([2000, 1750, 1250, 1000][i])
    headers = [40, 44, 56, 60] if gf else [96, 108, 132, 144]
    cases = {
        "buck": _bridge(i, gf),
        "switch": _case(
            "power_switch",
            ["drop", "off_current", "gate_energy"],
            header = _fingers(headers[i], 5000),
            rail_width = width,
            wire_width = width,
        ),
    }
    if gf:
        cases["fd"] = _amplifier("fd_ota", i, 10000, 2000, [12, 16])
        cases["miller"] = _amplifier("miller_ota", i, 7200, 1500, [10, 16])
        cases["folded"] = _case(
            "folded_cascode:folded_cascode_library",
            _AC + (["settling"] if i in (0, 3) else []),
            supply_width = _nm([650, 800, 1100, 1300][i]),
            input = _fingers([16, 20, 28, 32][i]),
        )
    else:
        cases["fd"] = _amplifier("fd_ota", i, 16400, 2700, [12, 20])
        cases["miller"] = _amplifier("miller_ota", i, 16400, 4300, [6, 12])
        cases["low"] = _case(
            "ota:ota_low_offset",
            _AC + ["gradient"],
            **{"load": dict(
                w = _nm([80000, 96000, 112000, 120000][i]),
                l = _nm([4000, 4000, 7000, 6000][i]),
                fingers = [16, 8, 16, 24][i],
            )}
        )
        cases["bank"] = _case(
            "mirror_bank",
            ["ratios", "output_step", "matching", "gradient"],
            reference_units = [1, 4, 1, 4][i],
            unit = _fingers([4, 1, 4, 1][i], [2000, 2000, 1800, 2200][i]),
        )
        cases["dac"] = _case(
            "current_dac",
            ["transfer", "code_transition", "matching", "gradient"],
            vss_width = _nm([400, 650, 750, 1000][i]),
            steering = dict(l = _nm([400, 450, 550, 600][i])),
        )
    return cases
