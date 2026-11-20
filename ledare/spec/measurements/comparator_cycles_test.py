"""ComparatorCycles (comparator_cycles.py), run as its program on a fixture
of Ledare's own whose figures its circuit gives, and its refusals.

The fixture is a comparator of ideal parts. Its outputs are sources that
reset to `_V` and `_V - _DELTA`, and in each evaluation the side that
loses falls to ground over `_TAU`, or neither moves, as `_DECIDED` says,
so that each cycle's decision, its time and its reset levels follow from
the waveforms. Its inputs are the top plates of capacitors whose bottom
plates the sources drive, as a DAC's, so that a step reaches an input by
the capacitors' share, which the input at the edge reads, and `outn`
couples into `inn` through `_CK`, which the kickback reads. Its supply
draws through a resistor, and its clock and its complement each drive one,
so that a cycle's energy is the charge that each drives over the cycle at
the supply's voltage. A divider of the PDK's resistors is the block under
test, whose middle, at half its top's voltage within a percent, the
precharge level reads.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence

import numpy as np
from google.protobuf.message import Message

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import rawfile
from ledare.sim.simulator import Result, Tran
from ledare.spec.measurements import comparator
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.measured import divider, measured, planned
from ledare.spec.measurements.measurement_type import Fixture
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_lib.load("gf180mcuD")

_V = 2.0
_T = 10e-9
_EDGE = 0.02 * _T
_COMMON = 1.0
# The outputs' reset levels, `_V` and `_V - _DELTA`, and how long the side
# that loses takes to fall to ground.
_DELTA = 0.05
_TAU = _T / 4
# Each cycle's sources' difference, the second and the third alike, and
# how its outputs decide.
_DIFFERENCES = (1e-3, -1e-3, -1e-3, 0.5e-3)
_DECIDED = (1, -1, 0, 1)
# The DAC's capacitors, from each source to its input and from the input to
# ground, and from outn to inn; the resistors beside the first, which set
# the inputs at DC.
_CA = 1e-12
_CB = 1e-12
_CK = 0.1e-12
_RD = 1e12
# The supply's load, and each clock's.
_RS = 10e3
_RC = 20e3
_RB = 40e3

# Where each cycle's evaluation starts, the clock's rising edge.
_STARTS = [_T / 2 + k * _T for k in range(len(_DIFFERENCES))]


def _outputs() -> tuple[list[tuple[float, float]], list[tuple[float, float]]]:
    """outp's and outn's waveforms: at their reset levels, `_V` and `_V -
    _DELTA`, but in each evaluation that decides, where the side that
    loses falls to ground over `_TAU` from the clock's rising edge, stays
    there until the clock starts to fall, and rises back over its edge."""
    reset = {"p": _V, "n": _V - _DELTA}
    points: dict[str, list[tuple[float, float]]] = {
        "p": [(0.0, _V)],
        "n": [(0.0, _V - _DELTA)],
    }
    for start, decided in zip(_STARTS, _DECIDED, strict=True):
        if decided == 0:
            continue
        loser = "n" if decided > 0 else "p"
        level = reset[loser]
        fall = start + _T / 2
        points[loser] += [
            (start, level),
            (start + _TAU, 0.0),
            (fall, 0.0),
            (fall + _EDGE, level),
        ]
    return points["p"], points["n"]


def _clock(
    initial: float,
    pulsed: float,
    *,
    edge: float = _EDGE,
    width: float = _T / 2 - _EDGE,
) -> parts.IdealPart:
    """A clock of `_T`, rising half a period in over `edge`, high for
    `width`: by default falling at the period's end."""
    return parts.vsource(
        initial,
        transient=parts.pulse(
            initial,
            pulsed,
            delay_s=_T / 2,
            rise_s=edge,
            fall_s=edge,
            width_s=width,
            period_s=_T,
        ),
    )


def _comparator(clock: parts.IdealPart | None = None) -> Block:
    """The ideal comparator (the module's docstring), its clock `clock`
    where it is given."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add("RS", parts.resistor(_RS), a="vdd", b="gnd")
    netlist.add("VCLK", clock or _clock(0.0, _V), p="clk", n="gnd")
    netlist.add("RC", parts.resistor(_RC), a="clk", b="gnd")
    netlist.add("VCLKB", _clock(_V, 0.0), p="clkb", n="gnd")
    netlist.add("RB", parts.resistor(_RB), a="clkb", b="gnd")
    for side in ("p", "n"):
        netlist.add(
            f"VIN{side.upper()}", parts.vsource(_COMMON), p=f"dac{side}", n="gnd"
        )
        netlist.add(f"CA{side}", parts.capacitor(_CA), a=f"dac{side}", b=f"in{side}")
        netlist.add(f"RD{side}", parts.resistor(_RD), a=f"dac{side}", b=f"in{side}")
        netlist.add(f"CB{side}", parts.capacitor(_CB), a=f"in{side}", b="gnd")
    netlist.add("CK", parts.capacitor(_CK), a="outn", b="inn")
    outp, outn = _outputs()
    netlist.add("VOUTP", parts.vsource(_V, transient=outp), p="outp", n="gnd")
    netlist.add("VOUTN", parts.vsource(_V - _DELTA, transient=outn), p="outn", n="gnd")
    netlist.add("VTOP", parts.vsource(_V), p="top", n="gnd")
    netlist.add("DUT", divider(_PDK), top="top", bottom="gnd")
    return netlist.build("ideal_comparator", [ground("gnd")])


def _parameters(
    differences: Sequence[float] = _DIFFERENCES, **changed: object
) -> ComparatorCyclesParameters:
    parameters = ComparatorCyclesParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_input=Net(name="inp"),
        negative_input=Net(name="inn"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        supply=Source(name="VDD"),
        clock=Source(name="VCLK"),
        other_clocks=[Source(name="VCLKB")],
        precharged=[Probe(name="DUT.mid")],
        differences=[Quantity(value=d, unit="V") for d in differences],
        commit_fraction=Quantity(value=0.1, unit="1"),
    )
    for name, value in changed.items():
        assert isinstance(value, Message)
        getattr(parameters, name).CopyFrom(value)
    return parameters


def _charge(initial: float, pulsed: float, ohms: float, start: float) -> float:
    """The charge that a clock of `initial` and `pulsed` drives into a
    resistor of `ohms` over the cycle about `start`, from half a period
    before it to half a period after, of its corners' waveform, which the
    trapezoidal rule integrates exactly."""
    times = [0.0]
    levels = [initial]
    for k in range(len(_STARTS) + 1):
        rise = _T / 2 + k * _T
        times += [rise, rise + _EDGE, rise + _T / 2, rise + _T / 2 + _EDGE]
        levels += [initial, pulsed, pulsed, initial]
    volts = np.asarray(levels)
    return analysis.integral(times, volts / ohms, start - _T / 2, start + _T / 2)


class ComparatorCyclesTest(unittest.TestCase):
    def test_the_cycles_of_the_ideal_comparator(self) -> None:
        result = unpack(
            measured("comparator_cycles", _parameters(), _comparator(), _PDK),
            ComparatorCyclesResult,
        )
        found = result.cycles
        self.assertEqual(len(found), len(_DIFFERENCES))
        # The share of a step that reaches each input, and of outn's fall
        # that reaches inn.
        positive_share = _CA / (_CA + _CB)
        negative_share = _CA / (_CA + _CB + _CK)
        kicked = _CK / (_CA + _CB + _CK)
        first = _DIFFERENCES[0]
        for k, (cycle, difference, decided, start) in enumerate(
            zip(found, _DIFFERENCES, _DECIDED, _STARTS, strict=True)
        ):
            with self.subTest(cycle=k):
                self.assertEqual(value_in(cycle.input_difference, "V"), difference)
                self.assertEqual(cycle.decision, decided)
                # Whether it decided its input's sign: the undecided third
                # cycle didn't, each other did.
                self.assertEqual(
                    cycle.decided, decided == (1 if difference > 0 else -1)
                )
                self.assertEqual(cycle.decided, k != 2)
                self.assertEqual(value_in(cycle.reset_high, "V"), _V)
                self.assertAlmostEqual(
                    value_in(cycle.reset_low, "V"), _V - _DELTA, delta=1e-12
                )
                self.assertAlmostEqual(
                    value_in(cycle.precharge_level, "V") / (_V / 2), 1, delta=0.01
                )
                # Each input steps from its DC value by its share of its
                # source's step from the first cycle's.
                at_edge = (
                    positive_share * (difference - first) / 2
                    + negative_share * (difference - first) / 2
                    + first
                )
                self.assertAlmostEqual(
                    value_in(cycle.input_at_edge, "V"), at_edge, delta=1e-9
                )
                if decided > 0:
                    # outn falls from its reset level: the outputs are half
                    # the supply apart, and a tenth of it, the commit, when
                    # it has fallen so far, which inn follows by its share.
                    fallen = _TAU * (_V / 2 - _DELTA) / (_V - _DELTA)
                    kickback = (0.1 * _V - _DELTA) * kicked
                elif decided < 0:
                    # outp falls from the supply: their difference passes
                    # 0 on its way to half the supply below it.
                    fallen = _TAU * (_DELTA + _V / 2) / _V
                    kickback = 0.0
                else:
                    fallen = float("inf")
                    kickback = 0.0
                self.assertAlmostEqual(
                    value_in(cycle.decision_time, "s"),
                    fallen - _EDGE / 2,
                    delta=1e-18,
                )
                self.assertAlmostEqual(
                    value_in(cycle.kickback, "V"), kickback, delta=1e-9
                )
                energy = _V * (
                    _V / _RS * _T
                    + _charge(0.0, _V, _RC, start)
                    + _charge(_V, 0.0, _RB, start)
                )
                self.assertEqual(cycle.energy.unit, "J")
                self.assertAlmostEqual(
                    value_in(cycle.energy, "J") / energy, 1, delta=1e-9
                )
                # The second cycle's input repeats in the third: its
                # residual, what the third finds left of it, is nothing.
                self.assertEqual(cycle.HasField("residual"), k == 1)
                if k == 1:
                    self.assertAlmostEqual(value_in(cycle.residual, "V"), 0, delta=1e-9)
                    self.assertEqual(
                        value_in(cycle.residual_magnitude, "V"),
                        abs(value_in(cycle.residual, "V")),
                    )
        # The residuals by cycle: the second's, whose input the third
        # repeats, by its position, and none of the others', whose next
        # inputs differ, or which have none after them.
        self.assertEqual(list(result.residuals), ["1"])
        self.assertEqual(result.residuals["1"], found[1].residual)

    def test_a_cycle_without_precharged_nets_has_no_precharge_level(self) -> None:
        parameters = _parameters()
        del parameters.precharged[:]
        (cycle, *_) = unpack(
            measured("comparator_cycles", parameters, _comparator(), _PDK),
            ComparatorCyclesResult,
        ).cycles
        self.assertFalse(cycle.HasField("precharge_level"))

    def test_its_transient_s_step_and_integration(self) -> None:
        """A 400th of the clock's period by the trapezoidal rule where its
        parameters state neither, as a spec measures; a finer step of its
        own and Gear's integration, as a script refines them; and a step of
        0 s refused."""
        differences = (1e-3, -1e-3)
        refined = _parameters(differences, max_step=Quantity(value=_T / 1600, unit="s"))
        refined.gear = True
        cases = [
            (_parameters(differences), Tran(_T / 400, 2 * _T, max_step_s=_T / 400)),
            (
                refined,
                Tran(_T / 1600, 2 * _T, max_step_s=_T / 1600, method="gear"),
            ),
        ]
        for parameters, transient in cases:
            with self.subTest(gear=parameters.gear):
                response = planned("comparator_cycles", parameters, _comparator(), _PDK)
                (simulation,) = response.planned.simulations
                self.assertEqual(
                    list(simulation.session.commands), [transient.command()]
                )
        stalled = _parameters(differences, max_step=Quantity(value=0.0, unit="s"))
        response = planned("comparator_cycles", stalled, _comparator(), _PDK)
        self.assertIn("a transient's step of 0 s", response.error)

    def test_what_it_refuses(self) -> None:
        """No cycles, a commit past a decision's half of the supply, and a
        clock that isn't a pulse rising half a period in."""
        cases = [
            (_parameters(differences=()), "no cycles"),
            (
                _parameters(commit_fraction=Quantity(value=0.5, unit="1")),
                "a commit at 0.5 of the supply",
            ),
            (_parameters(clock=Source(name="VDD")), "is no pulse"),
            (_parameters(clock=Source(name="VCLKB")), "pulses from 2 V to 0 V"),
        ]
        for parameters, message in cases:
            with self.subTest(message=message):
                response = planned("comparator_cycles", parameters, _comparator(), _PDK)
                self.assertIn(message, response.error)

    def test_a_clock_whose_readings_stand_outside_its_periods_is_refused(
        self,
    ) -> None:
        """A clock of 10 ns that rises at 5 ns over 0.2 ns and stays high
        for 8 ns, which a cycle's transient of 10 ns would end before its
        outputs are read, at 13 ns, and one whose edges, 3 ns, are longer
        than a quarter of its period, in which the inputs wouldn't settle
        while it is low."""
        cases = [
            (
                _clock(0.0, _V, width=8e-9),
                "the fixture's clock VCLK falls 1.32e-08 s into its period of 1e-08 s",
            ),
            (
                _clock(0.0, _V, edge=3e-9, width=_T / 2 - 3e-9),
                "the fixture's clock VCLK's edges of 3e-09 s are longer than a quarter",
            ),
        ]
        for clock, message in cases:
            with self.subTest(message=message):
                response = planned(
                    "comparator_cycles",
                    _parameters(differences=(1e-3,)),
                    _comparator(clock),
                    _PDK,
                )
                self.assertIn(message, response.error)

    def test_a_reading_past_the_transient_s_end_is_refused(self) -> None:
        """A transient of two cycles' fixture that ends before the second
        cycle's outputs are read, rather than its last sample's value read
        in their place."""
        fixture = Fixture(_comparator())
        timing = comparator.clock(fixture, Source(name="VCLK"))
        t = np.linspace(0.0, 1.5 * _T, 301)
        vectors: dict[str, np.ndarray] = {
            "time": t,
            "v(outp)": _V + 0 * t,
            "v(outn)": 0 * t,
        }
        result = Result(
            Tran(_T / 400, 1.5 * _T), rawfile.Plot("transient", vectors, list(vectors))
        )
        reading = comparator.Reading(
            positive_output=Net(name="outp"),
            negative_output=Net(name="outn"),
            timing=timing,
            supply=_V,
        )
        with self.assertRaisesRegex(ValueError, "the transient ends at 1.5e-08 s"):
            comparator.decisions(result, fixture, reading, 2)


if __name__ == "__main__":
    unittest.main()
