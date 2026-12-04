# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""PDK model-card coverage test for klu_refine.patch.

Verifies that every MOSFET and diode `.model` card in the pinned `gf180mcuD`
and `sky130A` PDKs uses a device model version and linear internal series
resistance mode covered by `klu_refine.patch`, except for an explicit, exact
allowlist of non-Ledare-drawable `sky130A` RF, high-voltage, SONOS, and
special SRAM cards.

If either pinned PDK adds a new MOSFET version (e.g. BSIM3 or BSIM4.7/4.8),
enables `rgateMod != 0`, `rbodyMod == 2`, `rdsMod != 0`, diode `rsw != 0`, or
diode `shmod != 0` outside the allowlist, this test fails so `klu_refine.patch`
is updated intentionally rather than silently losing coverage.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

from python.runfiles import runfiles

_PDKS: dict[str, str] = {
    "gf180mcu/PDK_ROOT": "gf180mcuD",
    "sky130/PDK_ROOT": "sky130A",
}

_MODEL_RE = re.compile(r"^\.model\s+(\S+)\s+([a-zA-Z0-9_]+)\s*(.*)$", re.IGNORECASE)
_PARAM_RE = re.compile(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*([^\s()]+)")
_INLINE_COMMENT_RE = re.compile(r"(?:\s+\$|\s*;)")

# Exact set of non-Ledare-drawable sky130A files containing cards outside the
# patched BSIM4v5 (rdsmod=0, rgatemod=0, rbodymod in {0,1}) / BSIM4v6
# (rdsmod=0, rgatemod=0, rbodymod=0) / DIO (rsw=0, shmod=0) scope:
#   - HV 16V/20V FETs (rdsmod=1 or version=4.62 with rbodymod=1)
#   - RF FETs (rdsmod=1, rgatemod=3)
#   - Special SRAM latch/pass and flash SONOS FETs (BSIM3v3.2, level=49)
_EXPECTED_UNCOVERED_FILES: dict[str, frozenset[str]] = {
    "gf180mcuD": frozenset(),
    "sky130A": frozenset(
        {
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__nfet_g5v0d16v0.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__pfet_20v0__subcircuit.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__pfet_g5v0d16v0.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__rf_nfet_01v8_b.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__rf_nfet_01v8_lvt_b.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__rf_nfet_g5v0d10v5_b.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__rf_pfet_01v8_b.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__special_nfet_latch.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__special_nfet_pass.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__special_nfet_pass_flash.pm3.spice",
            "libs.ref/sky130_fd_pr/spice/sky130_fd_pr__special_pfet_latch.pm3.spice",
            "libs.tech/ngspice/sonos_e/begin_of_life.pm3.spice",
            "libs.tech/ngspice/sonos_p/begin_of_life.pm3.spice",
            "libs.tech/ngspice/sonos_see_e/begin_of_life.pm3.spice",
            "libs.tech/ngspice/sonos_see_p/begin_of_life.pm3.spice",
        }
    ),
}


def _as_int(raw: str) -> int | None:
    try:
        val = float(raw)
    except ValueError:
        return None
    return int(val) if val.is_integer() else None


def _is_covered(mtype: str, params: dict[str, str]) -> bool:
    if mtype in ("nmos", "pmos"):
        level = _as_int(params.get("level", "1"))
        version = params.get("version", "")
        rdsmod = _as_int(params.get("rdsmod", "0"))
        rgatemod = _as_int(params.get("rgatemod", "0"))
        rbodymod = _as_int(params.get("rbodymod", "0"))
        if level == 54 and version.startswith("4.5"):
            return rdsmod == 0 and rgatemod == 0 and rbodymod in (0, 1)
        if level == 54 and version.startswith("4.6"):
            return rdsmod == 0 and rgatemod == 0 and rbodymod == 0
        return False
    if mtype == "d":
        rsw = _as_int(params.get("rsw", "0"))
        shmod = _as_int(params.get("shmod", "0"))
        return rsw == 0 and shmod == 0
    return True


def _iter_model_cards(
    root: Path,
) -> list[tuple[str, str, str, dict[str, str]]]:
    cards: list[tuple[str, str, str, dict[str, str]]] = []
    paths = sorted(
        path
        for pattern in ("libs.tech/ngspice/**/*", "libs.ref/*/spice/**/*")
        for path in root.glob(pattern)
        if path.is_file()
    )
    for path in paths:
        rel = str(path.relative_to(root))
        joined: list[str] = []
        for raw_line in path.read_text(errors="replace").splitlines():
            stripped = raw_line.strip()
            if not stripped or stripped.startswith("*"):
                continue
            stripped = _INLINE_COMMENT_RE.split(stripped, maxsplit=1)[0].strip()
            if not stripped:
                continue
            if stripped.startswith("+") and joined:
                joined[-1] += " " + stripped[1:].strip()
            else:
                joined.append(stripped)
        for card in joined:
            if not card.lower().startswith(".model "):
                continue
            match = _MODEL_RE.match(card)
            if match is None:
                continue
            name = match.group(1)
            mtype = match.group(2).lower()
            rest = match.group(3).strip()
            if rest.startswith("(") and rest.endswith(")"):
                rest = rest[1:-1]
            params = {
                pm.group(1).lower(): pm.group(2).strip("'\"")
                for pm in _PARAM_RE.finditer(rest)
            }
            cards.append((rel, name, mtype, params))
    return cards


class KluRefinePdkCardsTest(unittest.TestCase):
    def test_pinned_pdk_cards_match_patched_loaders(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        for marker, variant in _PDKS.items():
            with self.subTest(pdk=variant):
                located = rf.Rlocation(marker)
                self.assertIsNotNone(located, f"Missing PDK runfiles marker {marker}")
                assert located is not None
                root = Path(located).parent / variant
                cards = _iter_model_cards(root)

                mos_count = sum(1 for _, _, mt, _ in cards if mt in ("nmos", "pmos"))
                dio_count = sum(1 for _, _, mt, _ in cards if mt == "d")
                self.assertGreater(mos_count, 300, f"{variant}: too few MOSFET cards")
                self.assertGreater(dio_count, 10, f"{variant}: too few diode cards")

                uncovered_by_file: dict[str, list[str]] = {}
                for rel, name, mtype, params in cards:
                    if not _is_covered(mtype, params):
                        sig = (
                            f"{name} ({mtype}: "
                            f"level={params.get('level', '1')} "
                            f"version={params.get('version', '')} "
                            f"rdsmod={params.get('rdsmod', '0')} "
                            f"rgatemod={params.get('rgatemod', '0')} "
                            f"rbodymod={params.get('rbodymod', '0')} "
                            f"rsw={params.get('rsw', '0')} "
                            f"shmod={params.get('shmod', '0')})"
                        )
                        uncovered_by_file.setdefault(rel, []).append(sig)

                expected = _EXPECTED_UNCOVERED_FILES[variant]
                actual = frozenset(uncovered_by_file)
                unexpected = sorted(actual - expected)
                stale = sorted(expected - actual)
                self.assertEqual(
                    unexpected,
                    [],
                    f"{variant}: uncovered model cards in unexpected files: "
                    + "; ".join(f"{f}: {uncovered_by_file[f][0]}" for f in unexpected),
                )
                self.assertEqual(
                    stale,
                    [],
                    f"{variant}: allowlisted files no longer have uncovered cards: "
                    f"{stale}",
                )


if __name__ == "__main__":
    unittest.main()
