# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_hot_carriers` binary to Python's
`check_estimates.filled`, as the `hot_carriers` answers set's action filled
the catalogue before 2.16: on both PDKs' own answers and estimates, the
filled answer and each fill's record byte for byte, and the PDKs' compiled
tool configurations equal to it; and of made-up answers and estimates, the
same bytes, or the same refusal in the same words."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.quantity import quantity_pb2
from ledare.signoff.hot_carriers import hot_carriers_config_pb2

_RUNFILES = runfiles.Create()


def _rlocation(variable: str) -> Path:
    assert _RUNFILES is not None
    located = _RUNFILES.Rlocation(os.environ[variable])
    assert located is not None, f"{variable} is not in the runfiles"
    return Path(located)


def _python(
    own: signoff_pb2.HotCarriers, estimates: Sequence[estimates_pb2.PdkEstimate]
) -> bytes | str:
    """The tool's configuration as Python's fill makes it of `own` and
    `estimates`, or its refusal's words."""
    catalogue = signoff_pb2.HazardAnswers(hot_carriers=own)
    try:
        filled = check_estimates.filled(catalogue, estimates)
        records = [fill.record for fill in filled.fills]
    except (check_estimates.FillError, KeyError) as error:
        return str(error)
    return hot_carriers_config_pb2.HotCarriersConfig(
        own=own, answers=filled.answers.hot_carriers, fills=records
    ).SerializeToString(deterministic=True)


def _rust(
    own: signoff_pb2.HotCarriers, estimates: Sequence[estimates_pb2.PdkEstimate]
) -> bytes | str:
    """The tool's configuration as `fill_hot_carriers` writes it, or its
    refusal's words."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        root = Path(directory)
        own_path = root / "own.binpb"
        own_path.write_bytes(own.SerializeToString(deterministic=True))
        out = root / "out.binpb"
        arguments = [
            str(_rlocation("FILL_HOT_CARRIERS")),
            f"--hot-carriers={own_path}",
            f"--out={out}",
        ]
        for index, estimate in enumerate(estimates):
            path = root / f"estimate_{index}.binpb"
            path.write_bytes(estimate.SerializeToString(deterministic=True))
            arguments.append(f"--estimate={path}")
        ran = subprocess.run(arguments, capture_output=True, text=True, check=False)
        if ran.returncode != 0:
            return ran.stderr.strip().removeprefix("fill_hot_carriers: ")
        found = hot_carriers_config_pb2.HotCarriersConfig.FromString(out.read_bytes())
        return found.SerializeToString(deterministic=True)


def _pdk(
    prefix: str,
) -> tuple[signoff_pb2.HotCarriers, list[estimates_pb2.PdkEstimate]]:
    """A PDK's own answer, its tool's configuration's, and its estimates of
    the hazard, their read parts in their names' order."""
    own = hot_carriers_config_pb2.HotCarriersConfig.FromString(
        _rlocation(f"{prefix}_CONFIG").read_bytes()
    ).own
    estimates = [
        estimates_pb2.PdkEstimate.FromString(
            _rlocation(f"{prefix}_EST_{part}").read_bytes()
        )
        for part in ("DRAIN", "CURRENT")
    ]
    return own, estimates


def _estimate(
    name: str,
    hot_carriers: signoff_pb2.HotCarriers,
    firmness: estimate_part_pb2.Firmness = estimate_part_pb2.ROUGH,
) -> estimates_pb2.PdkEstimate:
    return estimates_pb2.PdkEstimate(
        name=name,
        phrase="a phrase",
        missing="what is missing",
        basis=estimate_part_pb2.RULE_OF_THUMB,
        firmness=firmness,
        source="a source",
        signoff=signoff_pb2.HazardAnswers(hot_carriers=hot_carriers),
    )


def _drain(fraction: float) -> signoff_pb2.HotCarriers:
    return signoff_pb2.HotCarriers(
        limits=signoff_pb2.HotCarrierFigures(
            drain=signoff_pb2.HotCarrierFigure(fraction=fraction)
        )
    )


def _current(na: float) -> signoff_pb2.HotCarriers:
    return signoff_pb2.HotCarriers(
        limits=signoff_pb2.HotCarrierFigures(
            current=signoff_pb2.HotCarrierFigure(
                per_square=quantity_pb2.Quantity(value=na, unit="nA")
            )
        )
    )


def _unchecked_figures() -> signoff_pb2.HotCarriers:
    return signoff_pb2.HotCarriers(
        source="a manual",
        guideline=True,
        limits=signoff_pb2.HotCarrierFigures(
            drain=signoff_pb2.HotCarrierFigure(
                unchecked=pdk_pb2.Unchecked(reason="no V_DS")
            ),
            current=signoff_pb2.HotCarrierFigure(
                unchecked=pdk_pb2.Unchecked(reason="no current")
            ),
        ),
    )


class ParityTest(unittest.TestCase):
    def test_each_pdks_configuration_is_pythons_fill(self) -> None:
        for prefix in ("GF180MCUD", "SKY130A"):
            with self.subTest(pdk=prefix):
                own, estimates = _pdk(prefix)
                expected = _python(own, estimates)
                assert isinstance(expected, bytes), expected
                self.assertEqual(_rust(own, estimates), expected)
                built = hot_carriers_config_pb2.HotCarriersConfig.FromString(
                    _rlocation(f"{prefix}_CONFIG").read_bytes()
                )
                self.assertEqual(built.SerializeToString(deterministic=True), expected)
                self.assertEqual(
                    [fill.estimate for fill in built.fills],
                    ["estimated_hot_carriers", "estimated_hot_carriers_current"],
                )

    def test_made_up_fills_and_refusals(self) -> None:
        whole = _drain(0.5)
        whole.guideline = True
        whole.source = "estimated"
        whole.limits.current.unchecked.reason = "left"
        given = signoff_pb2.HotCarriers(source="mine", guideline=True)
        given.limits.drain.fraction = 0.4
        given.limits.current.unchecked.reason = "none"
        sourced = _drain(0.5)
        sourced.source = "an estimate's"
        unchecked = signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
        cases: list[
            tuple[str, signoff_pb2.HotCarriers, list[estimates_pb2.PdkEstimate]]
        ] = [
            ("none", _unchecked_figures(), []),
            (
                "each figure",
                _unchecked_figures(),
                [
                    _estimate("estimated_a", _drain(0.5)),
                    _estimate("estimated_b", _current(100)),
                ],
            ),
            (
                "the whole answer, then a figure within",
                unchecked,
                [
                    _estimate("estimated_a", whole),
                    _estimate("estimated_b", _current(100)),
                ],
            ),
            ("the PDK's own figure", given, [_estimate("estimated_a", _drain(0.5))]),
            (
                "two estimates of one figure",
                _unchecked_figures(),
                [
                    _estimate("estimated_a", _drain(0.5)),
                    _estimate("estimated_b", _drain(0.6)),
                ],
            ),
            ("a source", _unchecked_figures(), [_estimate("estimated_a", sourced)]),
            (
                "an estimate of an unchecked answer",
                _unchecked_figures(),
                [_estimate("estimated_a", unchecked)],
            ),
            (
                "a whole answer twice",
                unchecked,
                [_estimate("estimated_a", whole), _estimate("estimated_b", whole)],
            ),
        ]
        for name, own, estimates in cases:
            with self.subTest(case=name):
                self.assertEqual(_rust(own, estimates), _python(own, estimates))


if __name__ == "__main__":
    unittest.main()
