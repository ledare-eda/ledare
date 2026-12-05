# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_electromigration` binary to answers.py, which wrote
each block's `electromigration` answers file before 2.16
(planned_estimates.py's `take`, check_estimates.py's `filled`): of each
PDK's limits and estimates, as a block takes every planned estimate,
declines one, or gives its own derating, with and without the tool's own
estimates, the filled limits, each fill's record and the planned columns
byte for byte; and of made-up estimates, the same refusal in the same
words."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import taken_estimates
from ledare.pdk import answers, descriptor_answers_pb2, estimate_part_pb2, pdk_pb2
from ledare.quantity import quantity_pb2
from ledare.signoff.electromigration import electromigration_config_pb2

_RUNFILES = runfiles.Create()
_COLUMN = "estimated_electromigration_at_125c"
_LICON = "estimated_licon_electromigration"


def _rlocation(variable: str) -> Path:
    assert _RUNFILES is not None
    located = _RUNFILES.Rlocation(os.environ[variable])
    assert located is not None, f"{variable} is not in the runfiles"
    return Path(located)


def _taken(
    root: Path, declined: Sequence[str], overrides: Mapping[str, float]
) -> Path | None:
    if not declined and not overrides:
        return None
    path = root / "taken.binpb"
    path.write_bytes(taken_estimates.message(declined, overrides).SerializeToString())
    return path


def _python(
    descriptor: Path,
    planned: Sequence[Path],
    checked: Sequence[Path],
    taken: Path | None,
    out: Path,
) -> bytes | str:
    """The block's answers of the descriptor as answers.py writes them, the
    electromigration limits' part of them, or its refusal's words."""
    arguments = [
        f"--descriptor={descriptor}",
        *(f"--planned={path}" for path in planned),
        *(f"--estimate={path}" for path in checked),
        *([f"--taken-estimates={taken}"] if taken else []),
        f"--out={out}",
    ]
    try:
        answers.main(arguments)
    except ValueError as error:
        return str(error)
    found = descriptor_answers_pb2.DescriptorAnswers.FromString(out.read_bytes())
    return electromigration_config_pb2.ElectromigrationConfig(
        answers=found.answers.electromigration,
        fills=found.fills,
        planned=found.planned,
    ).SerializeToString(deterministic=True)


def _rust(
    pdk: str,
    config: Path,
    planned: Sequence[Path],
    checked: Sequence[Path],
    taken: Path | None,
    out: Path,
) -> bytes | str:
    """The block's configuration as `fill_electromigration` writes it,
    without its own limits, which answers.py's file doesn't hold, or its
    refusal's words."""
    ran = subprocess.run(
        [
            str(_rlocation("FILL_ELECTROMIGRATION")),
            f"--pdk={pdk}",
            f"--config={config}",
            *(f"--planned={path}" for path in planned),
            *(f"--estimate={path}" for path in checked),
            *([f"--taken-estimates={taken}"] if taken else []),
            f"--out={out}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if ran.returncode != 0:
        return ran.stderr.strip().removeprefix("fill_electromigration: ")
    found = electromigration_config_pb2.ElectromigrationConfig.FromString(
        out.read_bytes()
    )
    found.ClearField("own")
    return found.SerializeToString(deterministic=True)


def _limit(layer: str, value: float, unit: str) -> pdk_pb2.CurrentLimit:
    return pdk_pb2.CurrentLimit(
        layer=layer, unidirectional=quantity_pb2.Quantity(value=value, unit=unit)
    )


def _part(
    name: str, columns: Sequence[tuple[float, Sequence[pdk_pb2.CurrentLimit]]]
) -> estimate_part_pb2.EstimatePart:
    found = estimate_part_pb2.EstimatePart(
        name=name,
        phrase="a phrase",
        missing="what is missing",
        basis=estimate_part_pb2.OTHER_PDK_FORMULA,
        firmness=estimate_part_pb2.ROUGH,
        source="a source",
    )
    for celsius, limits in columns:
        column = found.signoff.electromigration.limits.columns.add()
        column.temperature.CopyFrom(quantity_pb2.Quantity(value=celsius, unit="degC"))
        column.limits.extend(limits)
    return found


class ParityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def _both(
        self,
        pdk: str,
        planned: Sequence[Path],
        checked: Sequence[Path],
        declined: Sequence[str] = (),
        overrides: Mapping[str, float] = {},
        descriptor: Path | None = None,
        config: Path | None = None,
    ) -> tuple[bytes | str, bytes | str]:
        prefix = pdk.upper()
        taken = _taken(self.root, declined, overrides)
        return (
            _rust(
                pdk,
                config or _rlocation(f"{prefix}_CONFIG"),
                planned,
                checked,
                taken,
                self.root / "rust.binpb",
            ),
            _python(
                descriptor or _rlocation(f"{prefix}_DESCRIPTOR"),
                planned,
                checked,
                taken,
                self.root / "python.binpb",
            ),
        )

    def test_each_pdks_limits_as_a_block_takes_them(self) -> None:
        column = _rlocation("SKY130A_EST_COLUMN")
        licon = _rlocation("SKY130A_EST_LICON")
        cases: list[tuple[str, list[str], dict[str, float], list[Path]]] = [
            ("every estimate", [], {}, [licon]),
            ("the column alone", [], {}, []),
            ("the column declined", [_COLUMN], {}, [licon]),
            ("its own derating", [], {_COLUMN: 0.5}, [licon]),
        ]
        for name, declined, overrides, checked in cases:
            with self.subTest(case=name):
                rust, python = self._both(
                    "sky130A", [column], checked, declined, overrides
                )
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)
        rust, python = self._both("gf180mcuD", [], [])
        assert isinstance(python, bytes), python
        self.assertEqual(rust, python)

    def test_refusals_in_the_same_words(self) -> None:
        sky130 = pdk_pb2.Pdk.FromString(_rlocation("SKY130A_DESCRIPTOR").read_bytes())
        own = sky130.signoff.electromigration
        hottest = max(own.limits.columns, key=lambda c: c.temperature.value)
        every = list(hottest.limits)
        looser = [
            pdk_pb2.CurrentLimit(
                layer=limit.layer,
                below=limit.below,
                unidirectional=quantity_pb2.Quantity(
                    value=limit.unidirectional.value * 2, unit=limit.unidirectional.unit
                ),
            )
            for limit in every
        ]
        cases = {
            "a column below the hottest": [_part("estimated_a", [(80, every)])],
            "a looser hotter column": [_part("estimated_a", [(125, looser)])],
            "a figure that the PDK gives": [
                _part("estimated_a", [(90, [_limit(every[0].layer, 1, "mA/um")])])
            ],
            "two estimates of one column": [
                _part("estimated_a", [(125, every)]),
                _part("estimated_b", [(125, every)]),
            ],
            "a stranger layer": [
                _part("estimated_a", [(150, [_limit("nonesuch", 1, "mA")])])
            ],
        }
        for name, parts in cases.items():
            with self.subTest(case=name):
                paths = []
                for part in parts:
                    path = self.root / f"sky130A_{part.name}_read.binpb"
                    path.write_bytes(part.SerializeToString())
                    paths.append(path)
                rust, python = self._both("sky130A", [], paths)
                self.assertIsInstance(python, str)
                self.assertEqual(rust, python)


if __name__ == "__main__":
    unittest.main()
