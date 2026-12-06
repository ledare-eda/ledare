# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The requests of real pools' extractions and searches' advances hold no
simulated value (decisions/specs.md, "A measurement type is a program of its
own, ..."): every analysis's result of every call names its plot, the
solver's Arrow file, by its session's directory's name, a digest, the file's
name there and its points, and every series of it names its vector there,
holding neither real nor imaginary values. Of three pools, whose requests
were the largest of the repository's when they held values: the OTA's
before layout on sky130A, of sessions of several, noise analyses and the
models that deal mismatch; the StrongARM's, whose `decision_threshold`
search advances over three rounds; and the double tail's, whose
`comparator_offset` extraction was half a gigabyte."""

from __future__ import annotations

import os
import re
import unittest
from collections.abc import Iterator
from pathlib import Path

from python.runfiles import runfiles

from ledare.spec.measurements import protocol_pb2

_DIGEST = re.compile(r"[0-9a-f]{64}")
_PLOT_FILE = re.compile(r"(m[0-9]+_)?[0-9]+_[0-9]+\.arrow")
_MEMBER_FILE = re.compile(r"m[0-9]+_.*")


def _files() -> dict[str, list[Path]]:
    """Each pool's files of calls, by the pool's name, of the test's
    runfiles (`POOL_REQUESTS`)."""
    found = runfiles.Create()
    assert found is not None
    pools: dict[str, list[Path]] = {}
    for rlocation in os.environ["POOL_REQUESTS"].split():
        path = found.Rlocation(rlocation)
        assert path is not None, rlocation
        match = re.search(r"/([^/]+)_simulations/(extract|round_[0-9]+)/", rlocation)
        assert match is not None, rlocation
        pools.setdefault(match.group(1), []).append(Path(path))
    return pools


def _results(call: protocol_pb2.Request) -> list[protocol_pb2.SimulationResult]:
    """The results of `call`, an extraction or an advance."""
    kind = call.WhichOneof("call")
    if kind == "extract":
        return list(call.extract.results)
    if kind == "advance":
        return list(call.advance.results)
    raise AssertionError(f"{call.id} is a {kind}, not an extraction or an advance")


def _series(
    analysis: protocol_pb2.AnalysisResult,
) -> Iterator[tuple[str, protocol_pb2.Series]]:
    """Every series of `analysis`, each with what it is."""
    if analysis.HasField("sweep"):
        yield "the sweep", analysis.sweep
    for named in analysis.voltages:
        yield f"the voltage of {named.name}", named.values
    for named in analysis.currents:
        yield f"the current of {named.name}", named.values
    for probed in analysis.probes:
        yield f"the probe {probed.inside}.{probed.net}", probed.values
    if analysis.HasField("output_noise"):
        yield "the output noise", analysis.output_noise
    if analysis.HasField("input_noise"):
        yield "the input noise", analysis.input_noise


class PoolRequestsTest(unittest.TestCase):
    """Every pool's extractions and advances name their plots."""

    pools: dict[str, list[Path]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.pools = _files()

    def test_the_pools_are_given(self) -> None:
        self.assertEqual(
            sorted(self.pools),
            ["double_tail_sky130A", "ota_sky130A", "strongarm_sky130A"],
        )

    def test_every_result_names_its_plot_and_holds_no_value(self) -> None:
        for pool, paths in sorted(self.pools.items()):
            analyses = 0
            for path in paths:
                requests = protocol_pb2.Requests.FromString(path.read_bytes())
                for call in requests.requests:
                    for simulation in _results(call):
                        for analysis in simulation.analyses:
                            analyses += 1
                            where = f"{pool}: {path.parent.name}/{path.name}: {call.id}"
                            self.assertTrue(analysis.HasField("plot"), where)
                            plot = analysis.plot
                            self.assertRegex(plot.session, _DIGEST, where)
                            self.assertRegex(plot.file, _PLOT_FILE, where)
                            self.assertGreater(plot.points, 0, where)
                            self.assertTrue(analysis.HasField("sweep"), where)
                            for what, series in _series(analysis):
                                self.assertEqual(
                                    (len(series.real), len(series.imaginary)),
                                    (0, 0),
                                    f"{where}: {what} holds values",
                                )
                                self.assertTrue(
                                    series.HasField("vector"),
                                    f"{where}: {what} names no vector",
                                )
            self.assertGreater(analyses, 0, pool)

    def test_the_pools_cover_what_a_result_can_name(self) -> None:
        """What the pools' requests name, so that the test above holds of it:
        a member of a session of several, a session with the models that
        deal mismatch, a noise analysis's spectra, and each of a search's
        advances, its three rounds' of the StrongARM's."""
        members: set[str] = set()
        mismatch: set[str] = set()
        noise: set[str] = set()
        advanced: dict[str, set[str]] = {}
        for pool, paths in self.pools.items():
            for path in paths:
                requests = protocol_pb2.Requests.FromString(path.read_bytes())
                for call in requests.requests:
                    if call.WhichOneof("call") == "advance":
                        advanced.setdefault(pool, set()).add(path.parent.name)
                    for simulation in _results(call):
                        for analysis in simulation.analyses:
                            if _MEMBER_FILE.fullmatch(analysis.plot.file):
                                members.add(pool)
                            if analysis.plot.mismatch_models:
                                mismatch.add(pool)
                            if analysis.HasField("output_noise"):
                                noise.add(pool)
        self.assertIn("ota_sky130A", members)
        self.assertIn("ota_sky130A", noise)
        self.assertEqual(
            mismatch, {"double_tail_sky130A", "ota_sky130A", "strongarm_sky130A"}
        )
        self.assertEqual(
            advanced, {"strongarm_sky130A": {"round_1", "round_2", "round_3"}}
        )


if __name__ == "__main__":
    unittest.main()
