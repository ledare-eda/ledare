"""Solver sessions of several requests, as merging makes them
(ic/ledare/spec/merge): which requests share one, and that each request's
results are the same in it, to the bit, as alone."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ic.ledare.circuit import circuit_pb2
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    ground,
    inp,
    out,
    schematic,
    supply,
)
from ic.ledare.sim import kernel, session_pb2
from ic.ledare.sim.simulator import (
    Ac,
    Analysis,
    Op,
    Tran,
    _ngspice,
    _Simulator,
    member_result,
)
from ic.ledare.spec import preparation, preparation_pb2


def _sources(drive: float, bias: float, load: float = 1e3) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("drive", parts.vsource(drive, ac=1.0), p="voltage", n=GROUND)
    netlist.add("load", parts.resistor(load), a="voltage", b="current")
    netlist.add("bias", parts.isource(bias), p=GROUND, n="current")
    netlist.add("sink", parts.resistor(2e3), a="current", b=GROUND)
    return netlist.build("sources", [ground(GROUND)])


_INVERTER = """
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
"""


@schematic(
    parameters=NoParameters,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
    drawing=_INVERTER,
)
def inverter(p: NoParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "MP": core.pmos(w=4 * core.min_width_nm, l=core.min_length_nm),
        "MN": core.nmos(w=2 * core.min_width_nm, l=core.min_length_nm),
    }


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


def _requests(
    simulator: _Simulator, uses: list[tuple[Block, list[Analysis]]]
) -> dict[str, tuple[session_pb2.SessionRequest, int]]:
    found = {}
    for bench, analyses in uses:
        request, shared = simulator.shared_request(bench, analyses)
        found[kernel.digest(request)] = (request, shared)
    return found


def _waveforms(result: session_pb2.SessionResult) -> dict[str, bytes]:
    return {wave.name: wave.raw for wave in result.waveforms}


def _sessions(
    requests: dict[str, tuple[session_pb2.SessionRequest, int]],
) -> dict[tuple[str, ...], session_pb2.SessionRequest]:
    """The solver sessions that merging makes of `requests`, by the
    digests of theirs that each simulates."""
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        (root / "requests").mkdir()
        plan = preparation_pb2.Preparation(identity="combined_test")
        for digest, (request, shared) in requests.items():
            (root / "requests" / f"{digest}.binpb").write_bytes(
                request.SerializeToString(deterministic=True)
            )
            plan.invocations.add(id=digest).sessions.add(digest=digest, shared=shared)
        (root / "plan.binpb").write_bytes(plan.SerializeToString(deterministic=True))
        merged = preparation.merge(
            [root / "plan.binpb"], [root / "requests"], root / "sessions"
        )

        def read(digest: str) -> session_pb2.SessionRequest:
            return session_pb2.SessionRequest.FromString(
                (root / "sessions" / f"{digest}.binpb").read_bytes()
            )

        found = {tuple(s.members): read(s.digest) for s in merged.combined}
        together = {member for members in found for member in members}
        found.update({(d,): read(d) for d in requests if d not in together})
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
        session = found[members]
        self.assertEqual(
            [output.name for output in session.outputs],
            [
                f"m{position}_{output.name}"
                for position, digest in enumerate(members)
                for output in alike[digest][0].outputs
            ],
        )
        first, shared = alike[members[0]]
        self.assertTrue(session.deck.startswith(first.deck[:shared]))
        self.assertEqual(session.deck.count(first.deck[:shared]), 1)
        self.assertEqual(session.deck.count("\nop\n"), 4)

    def test_a_request_alone_is_its_own_session(self) -> None:
        requests = _requests(_Simulator(None), [(_sources(1.0, 1e-3), [Op()])])
        self.assertEqual(list(_sessions(requests)), [tuple(requests)])

    def test_a_request_shares_whole_lines(self) -> None:
        ((digest, (request, shared)),) = _requests(
            _Simulator(None), [(_sources(1.0, 1e-3), [Op()])]
        ).items()
        self.assertEqual(list(_sessions({digest: (request, 0)})), [(digest,)])
        with self.assertRaisesRegex(ValueError, "can't share"):
            _sessions({digest: (request, shared - 1)})

    def _check_alike(
        self,
        simulator: _Simulator,
        uses: list[tuple[Block, list[Analysis]]],
        root: Path,
    ) -> list[str]:
        """That a session of `uses` gives each of them, to the bit, what it
        gives alone; the digests of `uses`' requests, in their order there."""
        requests = _requests(simulator, uses)
        ((members, session),) = _sessions(requests).items()
        self.assertEqual(len(members), len(uses))
        ngspice, environment = _ngspice()
        together = kernel.execute(session, root, ngspice, environment, timeout=600)
        for position, digest in enumerate(members):
            own = member_result(together, position, digest)
            alone = kernel.execute(
                requests[digest][0], root, ngspice, environment, timeout=600
            )
            self.assertEqual(own.request_digest, digest)
            self.assertEqual(_waveforms(own), _waveforms(alone))
        return list(members)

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
        members = self._check_alike(_Simulator(None), uses, Path("."))
        first, _ = _Simulator(None).shared_request(*uses[0])
        self.assertEqual(members[0], kernel.digest(first))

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


if __name__ == "__main__":
    unittest.main()
