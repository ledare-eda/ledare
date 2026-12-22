# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions of several members, as the PDK's compile program groups a
stage's simulations into them (proposals/done/pdk_packages.md, "The compile
program's batch interface"): which simulations share one, and that each
simulation's member key and decoded results are the same, to the bit, in
it as alone, Monte Carlo samples' and their read-backs' too. Each
simulation is of a testbench at a condition, as a pool's are, compiled and
solved by the PDK's two programs in process (ledare/sim/kernel.py)."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Mapping, Sequence
from dataclasses import replace
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import index_pb2, kernel
from ledare.spec.conditions import Condition, _monte_carlo_conditions, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import sessions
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
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {pw}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {nw}, l = {length})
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


def _planned(
    condition: Condition,
    uses: Sequence[tuple[Block, Simulation]],
    session_seeds: Sequence[int] = (),
) -> list[protocol_pb2.PlannedSimulation]:
    """Each of `uses`' simulations compiled at `condition` as a call's plan
    is, a file of simulations of it alone, of a Monte Carlo sample in the
    session of `session_seeds` where they are given."""
    return [
        planned
        for bench, simulation in uses
        for planned in compiled(
            fixture_proto(bench),
            [simulation_proto(simulation)],
            condition,
            session_seeds=session_seeds,
        )
    ]


def _index(
    planned: Sequence[protocol_pb2.PlannedSimulation], pdk: Pdk
) -> tuple[index_pb2.Compiled, dict[str, dict[str, bytes]]]:
    """The index that the compile program writes of `planned`'s simulations
    compiled as one stage, and each set's requests, by their sessions."""
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        found, by_set = kernel.compile_batch(
            sessions.batch(planned), kernel.simulator(pdk), directory
        )
        requests = {
            name: {
                session: (
                    directory / "_requests" / name / f"{session}.binpb"
                ).read_bytes()
                for session, _ in listed
            }
            for name, listed in by_set.items()
        }
        return index_pb2.Compiled.FromString(found.index.read_bytes()), requests


def _members(index: index_pb2.Compiled) -> list[index_pb2.Member]:
    """Each simulation's member, in the stage's order."""
    return [index.members[located.member] for located in index.simulations]


def _values(simulated: sessions.Simulated, position: int) -> list[tuple[bytes, bytes]]:
    """The vectors that `simulated`'s result at `position` names, each its
    parts' bytes, in the order that it names them: of each analysis, its
    sweep, its nets', its sources', its probes' and its noise spectra's."""
    found = []
    for analysis in simulated.results[position].analyses:
        place = analysis.plot
        plot = simulated.plots.plot(place.set, place.session, place.file, place.points)
        series = [analysis.sweep]
        series += [named.values for named in analysis.voltages]
        series += [named.values for named in analysis.currents]
        series += [probe.values for probe in analysis.probes]
        for spectrum in ("output_noise", "input_noise"):
            if analysis.HasField(spectrum):
                series.append(getattr(analysis, spectrum))
        found += [plot.vector(each.vector) for each in series]
    return found


class CombineTest(unittest.TestCase):
    def setUp(self) -> None:
        self.ideal = _nominal(pdk_testing.load(_IDEAL))

    def test_simulations_of_one_structure_share_a_session(self) -> None:
        analyses = Simulation(analyses=(Op(), Ac(1, 10)))
        driven = _sources(2.0, -1e-3)
        alike = [(_sources(drive, 1e-3), analyses) for drive in (1.0, 1.25, 1.5)] + [
            (
                driven,
                Simulation(analyses=(Op(),), drives=_driven(driven, {"drive": 3})),
            )
        ]
        apart = [
            (_sources(1.0, 1e-3, load=2e3), analyses),
            (_sources(1.0, 1e-3), Simulation(analyses=(Op(), Tran(1e-4, 1e-3)))),
        ]
        index, requests = _index(_planned(self.ideal, alike + apart), self.ideal.pdk)
        members = _members(index)
        # The alike share one session; the other structure, and the
        # transient, are each alone.
        shared = {member.session for member in members[: len(alike)]}
        self.assertEqual(len(shared), 1)
        self.assertEqual(len({member.key for member in members[: len(alike)]}), 4)
        alone = [member.session for member in members[len(alike) :]]
        self.assertEqual(len(set(alone)), 2)
        self.assertFalse(shared & set(alone))
        self.assertEqual(sorted(requests["ordinary"]), sorted([*shared, *alone]))
        # Each member's operating point, and its capture's, in the one deck.
        (session,) = shared
        deck = requests["ordinary"][session].decode(errors="replace")
        self.assertEqual(deck.count("\nop\n"), 4)
        self.assertEqual(deck.count("\nop >& ledare_capture.log\n"), 4)

    def test_a_simulation_alone_is_its_own_session(self) -> None:
        index, requests = _index(
            _planned(self.ideal, [(_sources(1.0, 1e-3), Simulation(analyses=(Op(),)))]),
            self.ideal.pdk,
        )
        (member,) = index.members
        self.assertEqual(list(requests["ordinary"]), [member.session])
        self.assertEqual(requests["mismatch"], {})

    def _check_alike(
        self,
        condition: Condition,
        uses: Sequence[tuple[Block, Simulation]],
        session_seeds: Sequence[int] = (),
    ) -> list[index_pb2.Member]:
        """That `uses`' simulations, compiled at `condition` into one
        session, of a Monte Carlo sample in the session of `session_seeds`
        where they are given, each give, to the bit, what each gives alone,
        its member's key and its decoded results; their members, in their
        order."""
        planned = _planned(condition, uses, session_seeds)
        pdk = condition.pdk
        index, _ = _index(planned, pdk)
        members = _members(index)
        self.assertEqual(len({member.session for member in members}), 1)
        together = sessions.simulated(planned, pdk, "together", timeout=600)
        for position, simulation in enumerate(planned):
            with self.subTest(simulation=position):
                (alone,) = _members(_index([simulation], pdk)[0])
                self.assertEqual(alone.key, members[position].key)
                result = sessions.simulated([simulation], pdk, "alone", timeout=600)
                self.assertEqual(_values(result, 0), _values(together, position))
        return members

    def test_each_simulations_results_are_its_own_alone(self) -> None:
        # The first drives its sources otherwise than its fixture
        # (`Simulation.drives`), which its own lines set as it enters the
        # session, and the next set to their values again.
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
        members = self._check_alike(self.ideal, uses)
        # A session orders its members by their keys: the first is followed
        # by another.
        self.assertLess(
            sorted(member.key for member in members).index(members[0].key),
            len(members) - 1,
        )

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
        every simulation on one reading of the circuit, then on gf180mcuD the
        seed's read-back, once for them all; each simulation's results, its
        read-backs held, its own alone."""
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
                members = self._check_alike(sample, uses, seeds)
                self.assertTrue(all(member.set == "mismatch" for member in members))
                self.assertTrue(
                    all(list(member.seeds) == [1, 2, 3] for member in members)
                )
                # On gf180mcuD, the whole netlist's record and each seed's.
                reads = name == "gf180mcuD"
                self.assertEqual(
                    {member.HasField("whole") for member in members}, {reads}
                )


if __name__ == "__main__":
    unittest.main()
