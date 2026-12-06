# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_electromigration` binary to Python's
`planned_estimates.take` and `check_estimates.filled`: of each PDK's limits
and estimates, as a block takes every planned estimate, declines one, or gives
its own derating, with and without the tool's own estimates, the filled limits,
each fill's record and the planned columns byte for byte; and of made-up
estimates, the same refusal in the same words."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import taken_estimates
from ledare.pdk import (
    descriptor_answers,
    estimate_part_pb2,
    estimates,
    pdk_pb2,
    planned_estimates,
)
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


def _parts(pdk: str, paths: Sequence[Path]) -> list[estimate_part_pb2.EstimatePart]:
    return [
        estimates.parsed(
            pdk,
            path.name.removeprefix(f"{pdk}_").removesuffix("_read.binpb"),
            path.read_bytes(),
            estimate_part_pb2.EstimatePart,
        )
        for path in paths
    ]


def _python(
    descriptor: Path,
    config: Path,
    planned: Sequence[Path],
    checked: Sequence[Path],
    taken: Path | None,
) -> bytes | str:
    """The block's configuration as Python's `planned_estimates.take` builds it
    beside `config`'s own limits, or its refusal's words."""
    try:
        pdk = pdk_pb2.Pdk.FromString(descriptor.read_bytes())
        own = pdk_pb2.Electromigration.FromString(config.read_bytes())
        declined, overrides = taken_estimates.read([taken] if taken else [])
        found = descriptor_answers.record(
            planned_estimates.take(
                pdk,
                _parts(pdk.name, planned),
                _parts(pdk.name, checked),
                declined,
                overrides,
            )
        )
    except ValueError as error:
        return str(error)
    return electromigration_config_pb2.ElectromigrationConfig(
        own=own,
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
    """The raw bytes that `fill_electromigration` writes, or its refusal's
    words."""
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
    return out.read_bytes()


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
        config_path = config or _rlocation(f"{prefix}_CONFIG")
        return (
            _rust(
                pdk,
                config_path,
                planned,
                checked,
                taken,
                self.root / "rust.binpb",
            ),
            _python(
                descriptor or _rlocation(f"{prefix}_DESCRIPTOR"),
                config_path,
                planned,
                checked,
                taken,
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

    def test_refuses_unknown_fields_and_names_part_from_filename(self) -> None:
        unknown_field_100 = b"\xa0\x06\x81\x00"

        part_path = self.root / "sky130A_from_filename_read.binpb"
        part_path.write_bytes(
            _part("embedded_name", []).SerializeToString() + unknown_field_100
        )
        rust, python = self._both("sky130A", [], [part_path])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)
        assert isinstance(rust, str)
        self.assertIn("from_filename", rust)

        bad_config = self.root / "bad_config.binpb"
        bad_config.write_bytes(
            _rlocation("SKY130A_CONFIG").read_bytes() + unknown_field_100
        )
        err = _rust(
            "sky130A", bad_config, [], [], None, self.root / "out_bad_cfg.binpb"
        )
        self.assertIsInstance(err, str)
        assert isinstance(err, str)
        self.assertIn("failed to decode ledare.Electromigration", err)

        bad_taken = self.root / "bad_taken.binpb"
        bad_taken.write_bytes(unknown_field_100)
        err = _rust(
            "sky130A",
            _rlocation("SKY130A_CONFIG"),
            [],
            [],
            bad_taken,
            self.root / "out_bad_taken.binpb",
        )
        self.assertIsInstance(err, str)
        assert isinstance(err, str)
        self.assertIn("failed to decode ledare.TakenEstimates", err)


if __name__ == "__main__":
    unittest.main()
