# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The requests of real pools' extractions, searches' advances and spec views'
show calls hold no simulated value (decisions/specs.md, "A measurement type is
a program of its own, ..."): every analysis's result of every call names its
plot, the solver's Arrow file, by its session's directory's name, a digest,
the file's name there and its points, and every series of it names its vector
there, holding neither real nor imaginary values. Of three pools and their
pre-layout verification views, whose requests were among the largest of the
repository's when they held values: the OTA's before layout on sky130A, of
sessions of several, noise analyses and the models that deal mismatch; the
StrongARM's, whose `decision_threshold` search advances over three rounds and
shows its final stage's results; and the double tail's, whose
`comparator_offset` extraction was half a gigabyte and whose
`comparator_cycles` show requests were 31 MB."""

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


def _files(env_var: str, pattern: str) -> dict[str, list[Path]]:
    """Each pool's or view's files of calls, by its name, of the test's
    runfiles (`env_var`)."""
    found = runfiles.Create()
    assert found is not None
    grouped: dict[str, list[Path]] = {}
    for rlocation in os.environ[env_var].split():
        path = found.Rlocation(rlocation)
        assert path is not None, rlocation
        match = re.search(pattern, rlocation)
        assert match is not None, rlocation
        grouped.setdefault(match.group(1), []).append(Path(path))
    return grouped


def _results(call: protocol_pb2.Request) -> list[protocol_pb2.SimulationResult]:
    """The results of `call`, an extraction, an advance or a show."""
    kind = call.WhichOneof("call")
    if kind == "extract":
        return list(call.extract.results)
    if kind == "advance":
        return list(call.advance.results)
    if kind == "show":
        return list(call.show.results)
    raise AssertionError(
        f"{call.id} is a {kind}, not an extraction, an advance or a show"
    )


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
    """Every pool's extractions, advances and view show calls name their plots."""

    pools: dict[str, list[Path]]
    views: dict[str, list[Path]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.pools = _files(
            "POOL_REQUESTS", r"/([^/]+)_simulations/(extract|round_[0-9]+)/"
        )
        cls.views = _files(
            "SHOW_REQUESTS",
            r"/([^/]+)_prelayout_verification_view_schematic_figures/",
        )

    def _assert_named_analyses(
        self,
        grouped: dict[str, list[Path]],
        expected_kinds: set[str],
    ) -> None:
        for owner, paths in sorted(grouped.items()):
            analyses = 0
            for path in paths:
                requests = protocol_pb2.Requests.FromString(path.read_bytes())
                for call in requests.requests:
                    kind = call.WhichOneof("call")
                    where_call = f"{owner}: {path.parent.name}/{path.name}: {call.id}"
                    self.assertIn(kind, expected_kinds, where_call)
                    if kind == "show":
                        self.assertTrue(call.show.HasField("result"), where_call)
                    for simulation in _results(call):
                        for analysis in simulation.analyses:
                            analyses += 1
                            where = (
                                f"{owner}: {path.parent.name}/{path.name}: {call.id}"
                            )
                            self.assertTrue(analysis.HasField("plot"), where)
                            plot = analysis.plot
                            self.assertRegex(plot.session, _DIGEST, where)
                            self.assertRegex(plot.file, _PLOT_FILE, where)
                            self.assertGreater(plot.points, 0, where)
                            self.assertTrue(analysis.HasField("sweep"), where)
                            for what, series in _series(analysis):
                                # Step 3: remove this empty-inline check when
                                # Series.real and Series.imaginary are deleted.
                                self.assertEqual(
                                    (len(series.real), len(series.imaginary)),
                                    (0, 0),
                                    f"{where}: {what} holds values",
                                )
                                self.assertTrue(
                                    series.HasField("vector"),
                                    f"{where}: {what} names no vector",
                                )
            self.assertGreater(analyses, 0, owner)

    def test_the_pools_and_views_are_given(self) -> None:
        expected = ["double_tail_sky130A", "ota_sky130A", "strongarm_sky130A"]
        self.assertEqual(sorted(self.pools), expected)
        self.assertEqual(sorted(self.views), expected)

    def test_every_result_names_its_plot_and_holds_no_value(self) -> None:
        self._assert_named_analyses(self.pools, {"extract", "advance"})

    def test_every_show_result_names_its_plot_and_holds_no_value(self) -> None:
        self._assert_named_analyses(self.views, {"show"})

    def test_show_requests_keep_only_zero_suffix_calls_including_mc_sample_zero(
        self,
    ) -> None:
        """Show calls select exactly the `/0` calls of each type that shows
        (non-sample calls plus sample 0 of Monte Carlo populations), dropping
        higher Monte Carlo sample indices (`/1`, `/2`, ...), and leaving types
        that don't show empty."""
        expected_showing = {
            "double_tail_sky130A": {"comparator_cycles", "comparator_offset"},
            "ota_sky130A": {
                "amplifier_swing",
                "loop_gain",
                "open_loop_response",
                "output_noise",
            },
            "strongarm_sky130A": {
                "comparator_cycles",
                "comparator_offset",
                "decision_threshold",
            },
        }
        dropped_mc_samples: set[tuple[str, str]] = set()
        kept_mc_sample_zero: set[tuple[str, str]] = set()
        for owner, show_paths in sorted(self.views.items()):
            extract_by_type = {
                path.name.removesuffix(
                    "_requests.binpb"
                ): protocol_pb2.Requests.FromString(path.read_bytes())
                for path in self.pools[owner]
                if path.parent.name == "extract"
            }
            shown_types: set[str] = set()
            for path in show_paths:
                type_name = path.name.removesuffix("_requests.binpb")
                show_reqs = protocol_pb2.Requests.FromString(path.read_bytes())
                show_ids = [call.id for call in show_reqs.requests]
                for call_id in show_ids:
                    self.assertTrue(
                        call_id.endswith("/0"),
                        f"{owner}/{type_name}: unexpected non-/0 show call {call_id}",
                    )
                extract_ids = [call.id for call in extract_by_type[type_name].requests]
                expected_ids = [
                    call_id for call_id in extract_ids if call_id.endswith("/0")
                ]
                if type_name in expected_showing[owner]:
                    shown_types.add(type_name)
                    self.assertEqual(
                        show_ids,
                        expected_ids,
                        f"{owner}/{type_name}: show call ids must match /0 extract call ids",
                    )
                    if len(extract_ids) > len(expected_ids):
                        dropped_mc_samples.add((owner, type_name))
                        for call in show_reqs.requests:
                            if any(
                                analysis.plot.mismatch_models
                                for sim in call.show.results
                                for analysis in sim.analyses
                            ):
                                kept_mc_sample_zero.add((owner, type_name))
                else:
                    self.assertEqual(
                        show_ids,
                        [],
                        f"{owner}/{type_name}: non-showing type must have empty show requests",
                    )
            self.assertEqual(shown_types, expected_showing[owner], owner)
        expected_mc = {
            ("double_tail_sky130A", "comparator_offset"),
            ("strongarm_sky130A", "comparator_offset"),
        }
        self.assertEqual(dropped_mc_samples, expected_mc)
        self.assertEqual(kept_mc_sample_zero, expected_mc)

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

    def test_the_views_cover_what_a_show_result_can_name(self) -> None:
        """What the views' show requests name, so that the test above holds of
        them: a member of a session of several, a session with the models that
        deal mismatch (sample 0 of a Monte Carlo population), a noise
        analysis's spectra, and a multi-round search's final stage
        (`decision_threshold` on the StrongARM)."""
        members: set[str] = set()
        mismatch: set[str] = set()
        noise: set[str] = set()
        shown_types: dict[str, set[str]] = {}
        for view, paths in self.views.items():
            for path in paths:
                requests = protocol_pb2.Requests.FromString(path.read_bytes())
                if requests.requests:
                    shown_types.setdefault(view, set()).add(
                        path.name.removesuffix("_requests.binpb")
                    )
                for call in requests.requests:
                    for simulation in _results(call):
                        for analysis in simulation.analyses:
                            if _MEMBER_FILE.fullmatch(analysis.plot.file):
                                members.add(view)
                            if analysis.plot.mismatch_models:
                                mismatch.add(view)
                            if analysis.HasField("output_noise"):
                                noise.add(view)
        self.assertIn("ota_sky130A", members)
        self.assertIn("ota_sky130A", noise)
        self.assertEqual(mismatch, {"double_tail_sky130A", "strongarm_sky130A"})
        self.assertIn("decision_threshold", shown_types.get("strongarm_sky130A", set()))
        self.assertIn(
            "comparator_cycles", shown_types.get("double_tail_sky130A", set())
        )


if __name__ == "__main__":
    unittest.main()
