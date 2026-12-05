# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions of several requests, as merging makes them
(ledare/toolbox/ngspice/merge): which requests share one, and that each
request's results are the same in it, to the bit, as alone, Monte Carlo
samples' too. The requests are the deck compiler's
(ledare/toolbox/ngspice/compile), each of a
simulation of a testbench at a condition, as a pool's are."""

from __future__ import annotations

import functools
import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import kernel, session_pb2
from ledare.spec import _runner, preparation_pb2, recorded_plans
from ledare.spec.conditions import Condition, _monte_carlo_conditions, nominal
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Ac,
    Drive,
    Op,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import simulation_proto

# The PDK of the testbenches of ideal parts, the fastest to simulate:
# every deck is compiled on one.
_IDEAL = "gf180mcuD"


def _nominal(pdk: Pdk) -> Condition:
    (condition,) = nominal.resolve(pdk)
    return condition


def _sources(drive: float, bias: float, load: float = 1e3) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("drive", parts.vsource(drive, ac=1.0), p="voltage", n=GROUND)
    netlist.add("load", parts.resistor(load), a="voltage", b="current")
    netlist.add("bias", parts.isource(bias), p=GROUND, n="current")
    netlist.add("sink", parts.resistor(2e3), a="current", b=GROUND)
    return netlist.build("sources", [ground(GROUND)])


@schematic_script
def inverter(p: NoParameters, pdk: Pdk) -> str:
    del p
    core = pdk.device_class("core")
    pw = 4 * core.min_width_nm
    nw = 2 * core.min_width_nm
    length = core.min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {pw}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {nw}, l = {length})
    """


def _inverter_bench(pdk: Pdk, scale: float) -> Block:
    """The inverter at its input's threshold, about, at `scale` of the
    supply: as a corner's supplies' testbenches differ."""
    vdd = pdk.device_class("core").nominal_supply * scale
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "DUT", inverter(NoParameters(), pdk), a="in", y="out", vdd="vdd", vss=GROUND
    )
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    netlist.add("VIN", parts.vsource(vdd / 2, ac=1.0), p="in", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _driven(bench: Block, values: Mapping[str, float]) -> tuple[Drive, ...]:
    """Drives of `bench`'s own sources, by name, to the DC `values`, each
    keeping the rest of its value."""
    devices = {device.name: device for device in bench.module.netlist.devices}
    found = []
    for name, dc in values.items():
        device = devices[name]
        kind = device.WhichOneof("kind")
        assert kind in ("voltage_source", "current_source"), kind
        source = getattr(device, kind)
        value = circuit_pb2.SourceValue()
        value.CopyFrom(source.value)
        value.dc = dc
        found.append(Drive(name, value))
    return tuple(found)


# A request, the length of its shared lines and its seams
# (`PreparedSession.shared` and `seams`), and whether it simulates on the
# copy of the models that deals mismatch.
_Request = tuple[session_pb2.SessionRequest, int, tuple[int, ...], bool]


def _requests(
    condition: Condition,
    uses: list[tuple[Block, Simulation]],
    session_seeds: Sequence[int] = (),
) -> dict[str, _Request]:
    """Each of `uses`' simulations compiled at `condition`, of a Monte Carlo
    sample in the session of `session_seeds` where they are given, by its
    request's digest."""
    found = {}
    for bench, simulation in uses:
        (planned,) = compiled(
            fixture_proto(bench),
            [simulation_proto(simulation)],
            condition,
            session_seeds=session_seeds,
        )
        session = planned.session
        found[kernel.digest(planned.request)] = (
            planned.request,
            session.shared,
            tuple(session.seams),
            session.mismatch_models,
        )
    return found


def _outputs(
    request: session_pb2.SessionRequest,
    result: session_pb2.SessionResult,
    directory: Path,
) -> dict[str, bytes]:
    """Each output of `request`'s session, simulated into `directory`, by
    its name: a text output's bytes, and a plot's Arrow file's, which the
    kernel writes the same of the same values."""
    found = {wave.name: wave.raw for wave in result.waveforms}
    for output in request.outputs:
        if not output.text:
            found[output.name] = (
                directory / kernel.plot_file(output.name)
            ).read_bytes()
    return found


_MERGE = own_path("ledare/toolbox/ngspice/merge/preparation_merge")


@functools.cache
def _merge_tool() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_MERGE) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the merge tool ({_MERGE}) in runfiles")
    return path


def _merged(
    requests: dict[str, _Request], dealt: bool, root: Path
) -> preparation_pb2.Preparation:
    """The stage's plan that merging makes of `requests` in `root`, which
    writes its sessions' requests in `root`'s `sessions` and
    `mismatch_sessions`: with the models that deal mismatch where
    `dealt`."""
    (root / "requests").mkdir()
    plan = preparation_pb2.Preparation(identity="combined_test")
    for digest, (request, shared, seams, _) in requests.items():
        (root / "requests" / f"{digest}.binpb").write_bytes(
            request.SerializeToString(deterministic=True)
        )
        plan.invocations.add(id=digest).sessions.add(
            digest=digest, shared=shared, seams=seams, mismatch_models=dealt
        )
    (root / "plan.binpb").write_bytes(plan.SerializeToString(deterministic=True))
    merged = root / "merged.binpb"
    completed = subprocess.run(
        [
            _merge_tool(),
            f"--manifest={root / 'plan.binpb'}",
            f"--requests={root / 'requests'}",
            f"--output={merged}",
            f"--requests-output={root / 'sessions'}",
            f"--mismatch-requests-output={root / 'mismatch_sessions'}",
        ],
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise ValueError(
            f"the merge tool exited with {completed.returncode}: "
            + completed.stderr.decode(errors="replace").strip()
        )
    return preparation_pb2.Preparation.FromString(merged.read_bytes())


def _sessions(
    requests: dict[str, _Request], dealt: bool = False
) -> dict[tuple[str, ...], tuple[session_pb2.SessionRequest, tuple[str, ...]]]:
    """The solver sessions that merging makes of `requests`, by the
    digests of theirs that each simulates, each with the outputs that its
    members share (`CombinedSession.shared_outputs`): with the models that
    deal mismatch where `dealt`."""
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        merged = _merged(requests, dealt, root)
        into = root / ("mismatch_sessions" if dealt else "sessions")

        def read(digest: str) -> session_pb2.SessionRequest:
            return session_pb2.SessionRequest.FromString(
                (into / f"{digest}.binpb").read_bytes()
            )

        found = {
            tuple(s.members): (read(s.digest), tuple(s.shared_outputs))
            for s in merged.combined
        }
        models = {s.mismatch_models for s in merged.combined}
        assert models <= {dealt}, models
        together = {member for members in found for member in members}
        found.update({(d,): (read(d), ()) for d in requests if d not in together})
        return found


class CombineTest(unittest.TestCase):
    def setUp(self) -> None:
        self.ideal = _nominal(pdk_testing.load(_IDEAL))

    def test_requests_of_one_structure_share_a_session(self) -> None:
        analyses = Simulation(analyses=(Op(), Ac(1, 10)))
        driven = _sources(2.0, -1e-3)
        alike = _requests(
            self.ideal,
            [(_sources(drive, 1e-3), analyses) for drive in (1.0, 1.25, 1.5)]
            + [
                (
                    driven,
                    Simulation(analyses=(Op(),), drives=_driven(driven, {"drive": 3})),
                )
            ],
        )
        apart = _requests(
            self.ideal,
            [
                (_sources(1.0, 1e-3, load=2e3), analyses),
                (_sources(1.0, 1e-3), Simulation(analyses=(Op(), Tran(1e-4, 1e-3)))),
            ],
        )
        found = _sessions({**alike, **apart})
        # The other structure alone, and the transient.
        self.assertEqual(
            sorted(found), sorted([tuple(sorted(alike)), *((d,) for d in apart)])
        )
        members = tuple(sorted(alike))
        session, shared_outputs = found[members]
        self.assertEqual(shared_outputs, ())
        self.assertEqual(
            [output.name for output in session.outputs],
            [
                f"m{position}_{output.name}"
                for position, digest in enumerate(members)
                for output in alike[digest][0].outputs
            ],
        )
        first, shared, _, _ = alike[members[0]]
        self.assertTrue(session.deck.startswith(first.deck[:shared]))
        self.assertEqual(session.deck.count(first.deck[:shared]), 1)
        # Each request's operating point, and its capture's.
        self.assertEqual(session.deck.count("\nop\n"), 4)
        self.assertEqual(session.deck.count("\nop >& ledare_capture.log\n"), 4)

    def test_a_request_alone_is_its_own_session(self) -> None:
        requests = _requests(
            self.ideal, [(_sources(1.0, 1e-3), Simulation(analyses=(Op(),)))]
        )
        self.assertEqual(list(_sessions(requests)), [tuple(requests)])

    def test_a_request_shares_whole_lines(self) -> None:
        ((digest, (request, shared, _, _)),) = _requests(
            self.ideal, [(_sources(1.0, 1e-3), Simulation(analyses=(Op(),)))]
        ).items()
        self.assertEqual(
            list(_sessions({digest: (request, 0, (), False)})), [(digest,)]
        )
        with self.assertRaisesRegex(ValueError, "can't share"):
            _sessions({digest: (request, shared - 1, (), False)})

    def _alike(
        self, requests: dict[str, _Request], root: Path
    ) -> tuple[list[str], session_pb2.SessionRequest, tuple[str, ...]]:
        """That the one session that merging makes of `requests`, simulated
        with the models in `root`, gives each of them, to the bit, what it
        gives alone, each's own read from the stage's results as the
        runner reads them (`_runner.stage_result`); the digests of
        `requests`, in their order there, the session and the outputs that
        its members share."""
        ((dealt,),) = [{dealt for *_, dealt in requests.values()}]
        ngspice, environment = kernel.ngspice()
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            merged = _merged(requests, dealt, directory)
            (combined,) = merged.combined
            self.assertEqual(sorted(combined.members), sorted(requests))
            sessions = "mismatch_sessions" if dealt else "sessions"
            session = session_pb2.SessionRequest.FromString(
                (directory / sessions / f"{combined.digest}.binpb").read_bytes()
            )
            results = {False: directory / "results", True: directory / "mismatch"}
            for found in results.values():
                found.mkdir()
            (results[dealt] / combined.digest).mkdir()
            kernel.execute(
                session,
                root,
                ngspice,
                environment,
                timeout=600,
                directory=results[dealt] / combined.digest,
            )
            for digest in combined.members:
                own_digest, texts, plots = _runner.stage_result(
                    merged.SerializeToString(deterministic=True),
                    [str(results[False])],
                    [str(results[True])],
                    digest,
                    dealt,
                )
                own = dict(texts)
                own.update(
                    (name, Path(path).read_bytes()) for name, path in plots.items()
                )
                request = requests[digest][0]
                alone = directory / f"alone_{digest}"
                alone.mkdir()
                result = kernel.execute(
                    request, root, ngspice, environment, timeout=600, directory=alone
                )
                self.assertEqual(own_digest, digest)
                self.assertEqual(own, _outputs(request, result, alone))
        return list(combined.members), session, tuple(combined.shared_outputs)

    def _check_alike(
        self,
        condition: Condition,
        uses: list[tuple[Block, Simulation]],
        session_seeds: Sequence[int] = (),
    ) -> tuple[list[str], session_pb2.SessionRequest, tuple[str, ...]]:
        """`_alike` of `uses` compiled at `condition`, of a Monte Carlo
        sample in the session of `session_seeds` where they are given, on
        the condition's PDK's models or the copy that deals mismatch."""
        requests = _requests(condition, uses, session_seeds)
        ((dealt,),) = [{dealt for *_, dealt in requests.values()}]
        pdk = condition.pdk
        root = pdk_lib.mismatch_root(pdk) if dealt else pdk_lib.models_root(pdk)
        members, session, shared = self._alike(requests, root)
        self.assertEqual(len(members), len(uses))
        return members, session, shared

    def test_a_members_source_updates_in_its_analyses_are_its_own(self) -> None:
        """Of requests that set their sources' DC values inside their
        analyses, after an operating point's `destroy all`, as `_Simulator`
        wrote one (`Op(sources=...)`) and the deck compiler doesn't, each
        member's results in a session of them are its own alone, which a
        merge that dropped a member's `alter`s of its analyses would change:
        three requests of no PDK, recorded (testdata/source_updates.txtpb)."""
        recording = recorded_plans.load(
            own_path("ledare/spec/testdata/source_updates.txtpb")
        )
        (stage,) = recording.pools["source_updates"].stages
        found = {kernel.digest(request): request for request in recording.requests}
        requests = {
            session.digest: (
                found[session.digest],
                session.shared,
                tuple(session.seams),
                False,
            )
            for invocation in stage.plan.invocations
            for session in invocation.sessions
        }
        updated = "destroy all\nalter Ibias dc = 0.0\nalter Vdrive dc = 3.0\n"
        first = stage.requests[0]
        self.assertIn(updated, found[first].deck)
        members, session, _ = self._alike(requests, Path("."))
        self.assertEqual(session.deck.count(updated), 1)
        # A session orders its requests by their digests: the first is
        # followed by another.
        self.assertLess(members.index(first), len(members) - 1)

    def test_each_requests_results_are_its_own_alone(self) -> None:
        # The first drives its sources otherwise than its fixture
        # (`Simulation.drives`), which its own lines set as it enters the
        # session, and the next set to their values again. A source updated
        # inside a member's analyses is the recorded case's
        # (`test_a_members_source_updates_in_its_analyses_are_its_own`).
        first = _sources(1.26, 2e-3)
        uses: list[tuple[Block, Simulation]] = [
            (
                first,
                Simulation(
                    analyses=(Op(), Ac(1, 1e3)),
                    drives=_driven(first, {"drive": 2.5, "bias": 0}),
                ),
            ),
            (_sources(1.0, 1e-3), Simulation(analyses=(Op(), Ac(1, 1e3)))),
            (_sources(1.5, -1e-3), Simulation(analyses=(Op(), Ac(1, 1e3)))),
        ]
        members, _, _ = self._check_alike(self.ideal, uses)
        (digest,) = _requests(self.ideal, uses[:1])
        # A session orders its requests by their digests: the first is
        # followed by another.
        self.assertLess(members.index(digest), len(members) - 1)

    def test_a_corners_supplies_on_each_pdk(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                self._check_alike(
                    replace(_nominal(pdk), corner="ss", temperature_c=125.0),
                    [
                        (
                            _inverter_bench(pdk, scale),
                            Simulation(analyses=(Op(), Ac(1e3, 1e9))),
                        )
                        for scale in (0.9, 1.0, 1.1)
                    ],
                )

    def test_monte_carlo_samples_on_each_pdk(self) -> None:
        """A chunk of seeds of several measurements of one testbench, at
        several supplies, as a DAC's codes are: each seed's analyses of
        every request on one reading of the circuit, then on gf180mcuD the
        seed's read-back, once for them all, which reads it again negated;
        each request's results, its read-back's too, its own alone."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                seeds = (1, 2, 3)
                (sample,) = _monte_carlo_conditions(_nominal(pdk), 1)
                uses: list[tuple[Block, Simulation]] = [
                    (_inverter_bench(pdk, 1.0), Simulation(analyses=(Op(),))),
                    (
                        _inverter_bench(pdk, 1.1),
                        Simulation(analyses=(Op(), Ac(1e3, 1e9))),
                    ),
                    (_inverter_bench(pdk, 1.0), Simulation(analyses=(Ac(1e3, 1e9),))),
                ]
                _, session, shared = self._check_alike(sample, uses, seeds)
                ((alone, *_),) = _requests(sample, uses[:1], seeds).values()
                # The circuit read once a seed, and again negated on
                # gf180mcuD, as by a request alone.
                self.assertEqual(
                    session.deck.count("mc_source\n"), alone.deck.count("mc_source\n")
                )
                read = (
                    [f"stress_{seed}{tag}.show" for seed in seeds for tag in ("", "n")]
                    if name == "gf180mcuD"
                    else []
                )
                self.assertEqual(sorted(shared), read)


if __name__ == "__main__":
    unittest.main()
