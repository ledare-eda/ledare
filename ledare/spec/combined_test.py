# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions of several requests, as merging makes them
(ledare/spec/merge): which requests share one, and that each request's
results are the same in it, to the bit, as alone, Monte Carlo samples'
too."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import kernel, session_pb2
from ledare.sim.simulator import (
    Ac,
    Analysis,
    Op,
    Tran,
    _ngspice,
    _Simulator,
    member_result,
)
from ledare.spec import preparation, preparation_pb2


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


# A request, the length of its shared lines and its seams
# (`PreparedSession.shared` and `seams`).
_Request = tuple[session_pb2.SessionRequest, int, tuple[int, ...]]


def _requests(
    simulator: _Simulator, uses: list[tuple[Block, list[Analysis]]]
) -> dict[str, _Request]:
    found = {}
    for bench, analyses in uses:
        lowered = simulator.lowered(bench, analyses)
        found[kernel.digest(lowered.request)] = (
            lowered.request,
            lowered.shared,
            lowered.seams,
        )
    return found


def _waveforms(result: session_pb2.SessionResult) -> dict[str, bytes]:
    return {wave.name: wave.raw for wave in result.waveforms}


def _sessions(
    requests: dict[str, _Request], dealt: bool = False
) -> dict[tuple[str, ...], tuple[session_pb2.SessionRequest, tuple[str, ...]]]:
    """The solver sessions that merging makes of `requests`, by the
    digests of theirs that each simulates, each with the outputs that its
    members share (`CombinedSession.shared_outputs`): with the models that
    deal mismatch where `dealt`."""
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        (root / "requests").mkdir()
        plan = preparation_pb2.Preparation(identity="combined_test")
        for digest, (request, shared, seams) in requests.items():
            (root / "requests" / f"{digest}.binpb").write_bytes(
                request.SerializeToString(deterministic=True)
            )
            plan.invocations.add(id=digest).sessions.add(
                digest=digest, shared=shared, seams=seams, mismatch_models=dealt
            )
        (root / "plan.binpb").write_bytes(plan.SerializeToString(deterministic=True))
        merged = preparation.merge(
            root / "plan.binpb",
            root / "requests",
            root / "sessions",
            root / "mismatch_sessions",
        )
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
    def test_requests_of_one_structure_share_a_session(self) -> None:
        analyses: list[Analysis] = [Op(), Ac(1, 10)]
        alike = _requests(
            _Simulator(None),
            [(_sources(drive, 1e-3), analyses) for drive in (1.0, 1.25, 1.5)]
            + [(_sources(2.0, -1e-3), [Op(sources={"drive": 3})])],
        )
        apart = _requests(
            _Simulator(None),
            [
                (_sources(1.0, 1e-3, load=2e3), analyses),
                (_sources(1.0, 1e-3), [Op(), Tran(1e-4, 1e-3)]),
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
        first, shared, _ = alike[members[0]]
        self.assertTrue(session.deck.startswith(first.deck[:shared]))
        self.assertEqual(session.deck.count(first.deck[:shared]), 1)
        # Each request's operating point, and its capture's.
        self.assertEqual(session.deck.count("\nop\n"), 4)
        self.assertEqual(session.deck.count("\nop >& ledare_capture.log\n"), 4)

    def test_a_request_alone_is_its_own_session(self) -> None:
        requests = _requests(_Simulator(None), [(_sources(1.0, 1e-3), [Op()])])
        self.assertEqual(list(_sessions(requests)), [tuple(requests)])

    def test_a_request_shares_whole_lines(self) -> None:
        ((digest, (request, shared, _)),) = _requests(
            _Simulator(None), [(_sources(1.0, 1e-3), [Op()])]
        ).items()
        self.assertEqual(list(_sessions({digest: (request, 0, ())})), [(digest,)])
        with self.assertRaisesRegex(ValueError, "can't share"):
            _sessions({digest: (request, shared - 1, ())})

    def _check_alike(
        self,
        simulator: _Simulator,
        uses: list[tuple[Block, list[Analysis]]],
        root: Path,
    ) -> tuple[list[str], session_pb2.SessionRequest, tuple[str, ...]]:
        """That a session of `uses` gives each of them, to the bit, what it
        gives alone; the digests of `uses`' requests, in their order there,
        the session and the outputs that its members share."""
        requests = _requests(simulator, uses)
        ((members, (session, shared)),) = _sessions(
            requests, simulator.mismatch_models
        ).items()
        self.assertEqual(len(members), len(uses))
        ngspice, environment = _ngspice()
        together = kernel.execute(session, root, ngspice, environment, timeout=600)
        for position, digest in enumerate(members):
            own = member_result(together, position, digest, shared)
            alone = kernel.execute(
                requests[digest][0], root, ngspice, environment, timeout=600
            )
            self.assertEqual(own.request_digest, digest)
            self.assertEqual(_waveforms(own), _waveforms(alone))
        return list(members), session, shared

    def test_each_requests_results_are_its_own_alone(self) -> None:
        # The first sets the sources in its own analyses, which the next set
        # to their values again.
        uses: list[tuple[Block, list[Analysis]]] = [
            (
                _sources(1.26, 2e-3),
                [Op(sources={"drive": 3, "bias": 0}), Ac(1, 1e3)],
            ),
            (_sources(1.0, 1e-3), [Op(), Ac(1, 1e3)]),
            (_sources(1.5, -1e-3), [Op(), Ac(1, 1e3)]),
        ]
        members, _, _ = self._check_alike(_Simulator(None), uses, Path("."))
        first, _ = _Simulator(None).shared_request(*uses[0])
        # A session orders its requests by their digests: the first is
        # followed by another.
        self.assertLess(members.index(kernel.digest(first)), len(members) - 1)

    def test_a_corners_supplies_on_each_pdk(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                self._check_alike(
                    _Simulator(pdk, "ss", 125.0),
                    [
                        (_inverter_bench(pdk, scale), [Op(), Ac(1e3, 1e9)])
                        for scale in (0.9, 1.0, 1.1)
                    ],
                    pdk_lib.models_root(pdk),
                )

    def test_monte_carlo_samples_on_each_pdk(self) -> None:
        """A chunk of seeds of several measurements of one testbench, at
        several supplies, as a DAC's codes are: each seed's analyses of
        every request on one reading of the circuit, then on gf180mcuD the
        seed's read-back, once for them all, which reads it again negated;
        each request's results, its read-back's too, its own alone."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                params = tuple(
                    (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
                )
                seeds = (1, 2, 3)
                simulator = _Simulator(
                    pdk,
                    params=params,
                    seed=1,
                    session_seeds=seeds,
                    mismatch=True,
                )
                uses: list[tuple[Block, list[Analysis]]] = [
                    (_inverter_bench(pdk, 1.0), [Op()]),
                    (_inverter_bench(pdk, 1.1), [Op(), Ac(1e3, 1e9)]),
                    (_inverter_bench(pdk, 1.0), [Ac(1e3, 1e9)]),
                ]
                _, session, shared = self._check_alike(
                    simulator, uses, pdk_lib.mismatch_root(pdk)
                )
                (alone, _, _), *_ = _requests(simulator, uses[:1]).values()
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
