# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate `external_spice` held to external_spice.py
(external_spice_parity.py): two netlists in the extraction's form, one of
each PDK, and mutations of them, parsed by both, with and without the
names that Magic makes up, their values read by both, and each PDK's
vocabulary; without a descriptor too; and the harness itself telling a
difference. The parity aspect holds every block's extracted netlist."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.circuit import external_spice_parity
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path


def _fixture(name: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(own_path(f"ledare/circuit/testdata/{name}"))
    assert found is not None
    return Path(found).read_text()


class ParityTest(unittest.TestCase):
    def test_each_pdks_netlist_and_its_mutations(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                text = _fixture(f"pair_{pdk}.spice")
                found = external_spice_parity.probe(
                    "pair",
                    external_spice_parity.mutations(text),
                    [
                        *external_spice_parity.NUMBERS,
                        *external_spice_parity.values(text),
                    ],
                )
                self.assertGreater(len(found.cases), 300)
                self.assertEqual(
                    {case.generated for case in found.cases}, {False, True}
                )
                loaded = pdk_testing.load(pdk)
                self.assertEqual(external_spice_parity.differences(found, loaded), [])
                # Some of them parse, and some are refused.
                readings = external_spice_parity.python_readings(found, loaded)
                kinds = {reading.WhichOneof("result") for reading in readings.readings}
                self.assertEqual(kinds, {"parsed", "error"})

    def test_without_a_descriptor(self) -> None:
        text = _fixture("pair_sky130A.spice")
        found = external_spice_parity.probe(
            "pair", external_spice_parity.mutations(text), external_spice_parity.NUMBERS
        )
        self.assertEqual(external_spice_parity.differences(found, None), [])

    def test_a_configuration_that_gives_the_netlisters_parameter(self) -> None:
        sky130 = pdk_testing.load("sky130A")
        simulation = simulation_pb2.Simulation()
        simulation.CopyFrom(pdk_lib.simulation_of(sky130))
        simulation.mosfet_parameters.append("Ledare_Stress_on")
        given = pdk_lib.with_simulation(sky130.descriptor, simulation)
        found = external_spice_parity.probe("m", [""], [])
        self.assertEqual(external_spice_parity.differences(found, given), [])
        readings = external_spice_parity.python_readings(found, given)
        self.assertIn("Ledare_Stress_on", readings.vocabulary.error)

    def test_a_file_of_other_line_ends_end_to_end(self) -> None:
        # The program, as the aspect runs it: each language reads the file
        # as its callers read one, its line ends made "\n", and both parse
        # it; given the text itself, both refuse its carriage returns.
        text = _fixture("pair_sky130A.spice")
        root = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        for name, ends in (("crlf", "\r\n"), ("cr", "\r")):
            with self.subTest(ends=name):
                path = root / f"pair_{name}.spice"
                path.write_bytes(text.replace("\n", ends).encode())
                out = root / f"{name}.txt"
                self.assertEqual(
                    external_spice_parity.main(
                        [
                            f"--extracted={path}",
                            f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
                            f"--out={out}",
                        ]
                    ),
                    0,
                )
                # The file itself reached both readers, in both modes.
                self.assertIn(", 2 of them the file itself,", out.read_text())
                found = external_spice_parity.probe(
                    "pair", [text.replace("\n", ends)], []
                )
                loaded = pdk_testing.load("sky130A")
                readings = external_spice_parity.python_readings(found, loaded)
                self.assertEqual(
                    {reading.WhichOneof("result") for reading in readings.readings},
                    {"error"},
                )
                self.assertEqual(external_spice_parity.differences(found, loaded), [])

    def test_the_harness_tells_a_difference(self) -> None:
        found = external_spice_parity.probe("m", ["* only a comment"], ["1"])
        python = external_spice_parity.python_readings(found, None)
        changed = type(python)()
        changed.CopyFrom(python)
        changed.readings[0].error += "!"
        with mock.patch.object(
            external_spice_parity, "rust_readings", return_value=changed
        ):
            self.assertEqual(len(external_spice_parity.differences(found, None)), 1)


if __name__ == "__main__":
    unittest.main()
